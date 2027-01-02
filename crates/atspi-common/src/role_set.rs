// Modified for nexaccess in 2026 (a file of its own, reads sets of any length). See NOTICE.md.
// From atspi-common (https://github.com/odilia-app/atspi/pull/358).

use serde::{de::Error, Deserialize, Deserializer, Serialize, Serializer};
use std::iter::FusedIterator;
use zbus::{Signature, Type};

use crate::Role;

/// The bitflag representation of all roles an object may have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct RoleSet([i32; 5]);

fn element_idx_and_bit_for(role: Role) -> (usize, usize) {
	let role_val = role as usize;
	let index = role_val / 32;
	debug_assert!(index < RoleSet::empty().0.len());
	let bit = role_val % 32;
	(index, bit)
}

impl RoleSet {
	/// Create a new `RoleSet` from a collection of roles.
	pub fn new<I>(roles: I) -> Self
	where
		I: IntoIterator<Item = Role>,
	{
		Self::from_iter(roles)
	}

	/// Create an empty `RoleSet`.
	#[must_use]
	pub const fn empty() -> Self {
		Self([0; 5])
	}

	/// Checks if all roles are unset.
	#[must_use]
	pub fn is_empty(&self) -> bool {
		self.0.iter().all(|&bits| bits == 0)
	}

	/// Checks if a specific [`Role`] is in the set.
	#[must_use]
	pub fn contains(&self, role: Role) -> bool {
		let (index, bit) = element_idx_and_bit_for(role);
		if let Some(&bits) = self.0.get(index) {
			(bits >> bit) & 0b1 == 0b1
		} else {
			false
		}
	}

	/// Inserts a [`Role`] into the set.
	pub fn insert(&mut self, role: Role) {
		let (index, bit) = element_idx_and_bit_for(role);
		if let Some(bits) = self.0.get_mut(index) {
			*bits |= 1 << bit;
		}
	}

	/// Removes a [`Role`] from the set.
	pub fn remove(&mut self, role: Role) {
		let (index, bit) = element_idx_and_bit_for(role);
		if let Some(bits) = self.0.get_mut(index) {
			*bits &= !(1 << bit);
		}
	}

	/// Toggles a [`Role`] in the set.
	pub fn toggle(&mut self, role: Role) {
		let (index, bit) = element_idx_and_bit_for(role);
		if let Some(bits) = self.0.get_mut(index) {
			*bits ^= 1 << bit;
		}
	}

	/// Returns the raw bits representing the set.
	#[must_use]
	pub fn bits(&self) -> [i32; 5] {
		self.0
	}

	/// Returns an iterator yielding each set [`Role`].
	#[must_use]
	pub fn iter(&self) -> RoleSetIterator {
		RoleSetIterator { set: *self, index: 0, remaining: self.len() }
	}

	/// Returns the number of roles in this set.
	#[must_use]
	pub fn len(&self) -> usize {
		self.0.iter().map(|&bits| (bits).count_ones()).sum::<u32>() as usize
	}
}

impl IntoIterator for RoleSet {
	type IntoIter = RoleSetIterator;
	type Item = Role;

	fn into_iter(self) -> Self::IntoIter {
		self.iter()
	}
}

impl IntoIterator for &RoleSet {
	type IntoIter = RoleSetIterator;
	type Item = Role;

	fn into_iter(self) -> Self::IntoIter {
		self.iter()
	}
}

impl FromIterator<Role> for RoleSet {
	fn from_iter<I: IntoIterator<Item = Role>>(iter: I) -> Self {
		let mut set = Self::empty();
		for role in iter {
			set.insert(role);
		}
		set
	}
}

impl<'a> FromIterator<&'a Role> for RoleSet {
	fn from_iter<I: IntoIterator<Item = &'a Role>>(iter: I) -> Self {
		let mut set = Self::empty();
		for &role in iter {
			set.insert(role);
		}
		set
	}
}

impl From<Role> for RoleSet {
	fn from(value: Role) -> Self {
		let mut set = Self::empty();
		set.insert(value);
		set
	}
}

impl std::ops::BitXor for RoleSet {
	type Output = RoleSet;

	fn bitxor(self, other: Self) -> Self::Output {
		RoleSet(std::array::from_fn(|i| self.0[i] ^ other.0[i]))
	}
}

impl std::ops::BitXorAssign for RoleSet {
	fn bitxor_assign(&mut self, other: Self) {
		*self = *self ^ other;
	}
}

impl std::ops::BitOr for RoleSet {
	type Output = RoleSet;

	fn bitor(self, other: Self) -> Self::Output {
		RoleSet(std::array::from_fn(|i| self.0[i] | other.0[i]))
	}
}

impl std::ops::BitOrAssign for RoleSet {
	fn bitor_assign(&mut self, other: Self) {
		*self = *self | other;
	}
}

impl std::ops::BitAnd for RoleSet {
	type Output = RoleSet;

	fn bitand(self, other: Self) -> Self::Output {
		RoleSet(std::array::from_fn(|i| self.0[i] & other.0[i]))
	}
}

impl std::ops::BitAndAssign for RoleSet {
	fn bitand_assign(&mut self, other: Self) {
		*self = *self & other;
	}
}

/// The roles of a [`RoleSet`], one by one. Made by its `iter` and `into_iter`.
#[derive(Clone, Debug)]
pub struct RoleSetIterator {
	set: RoleSet,
	index: u32,
	remaining: usize,
}

impl Iterator for RoleSetIterator {
	type Item = Role;

	fn next(&mut self) -> Option<Self::Item> {
		if self.remaining == 0 {
			return None;
		}

		while let Ok(role) = Role::try_from(self.index) {
			self.index += 1;
			if self.set.contains(role) {
				self.remaining -= 1;
				return Some(role);
			}
		}
		None
	}

	fn size_hint(&self) -> (usize, Option<usize>) {
		(self.remaining, Some(self.remaining))
	}
}

impl FusedIterator for RoleSetIterator {}

impl ExactSizeIterator for RoleSetIterator {
	fn len(&self) -> usize {
		self.remaining
	}
}

impl<'de> Deserialize<'de> for RoleSet {
	fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
		// libatspi sends four numbers, others may send more.
		let words = Vec::<i32>::deserialize(deserializer)?;
		(0u32..)
			.zip(words)
			.flat_map(|(index, word)| {
				(0..32).filter(move |bit| word & (1 << bit) != 0).map(move |bit| index * 32 + bit)
			})
			.map(|role| Role::try_from(role).map_err(D::Error::custom))
			.collect()
	}
}

impl Serialize for RoleSet {
	fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
		serializer.collect_seq(self.0)
	}
}

impl Type for RoleSet {
	const SIGNATURE: &'static Signature = <Vec<i32> as Type>::SIGNATURE;
}

#[cfg(test)]
mod tests {
	use super::RoleSet;
	use crate::{MatchType, ObjectMatchRule, Role};
	use zbus::wire::{serialized::Context, to_bytes, LE};

	#[test]
	fn the_last_role_is_the_last() {
		assert!(Role::try_from(Role::LAST_VARIANT as u32 + 1).is_err());
	}

	#[test]
	fn holds_every_role() {
		let all: Vec<Role> =
			(0..=Role::LAST_VARIANT as u32).map(|role| Role::try_from(role).unwrap()).collect();
		let set = RoleSet::new(all.iter().copied());
		assert_eq!(set.len(), all.len());
		assert_eq!(set.iter().collect::<Vec<_>>(), all);
	}

	#[test]
	fn insert_remove_and_toggle() {
		let mut set = RoleSet::empty();
		assert!(set.is_empty());
		set.insert(Role::Heading);
		set.insert(Role::Switch);
		set.toggle(Role::Heading);
		assert!(!set.contains(Role::Heading) && set.contains(Role::Switch));
		set.remove(Role::Switch);
		assert!(set.is_empty());
	}

	#[test]
	fn reads_back_what_it_writes() {
		let set = RoleSet::new([Role::Alert, Role::Heading, Role::Switch]);
		let encoded = to_bytes(Context::new(LE, 0), &set).unwrap();
		assert_eq!(encoded.deserialize::<RoleSet>().unwrap().0, set);
	}

	#[test]
	fn reads_the_four_numbers_of_libatspi() {
		let words = vec![1i32 << 2, 0, 1 << 19, 0];
		let encoded = to_bytes(Context::new(LE, 0), &words).unwrap();
		let expected = RoleSet::new([Role::Alert, Role::Heading]);
		assert_eq!(encoded.deserialize::<RoleSet>().unwrap().0, expected);
	}

	#[test]
	fn an_unknown_role_is_an_error() {
		let encoded = to_bytes(Context::new(LE, 0), &vec![0i32, 0, 0, 0, i32::MIN]).unwrap();
		assert!(encoded.deserialize::<RoleSet>().is_err());
	}

	#[test]
	fn makes_the_same_rule_as_a_list() {
		let roles = [Role::Alert, Role::Heading];
		assert_eq!(
			ObjectMatchRule::builder().role_set(RoleSet::new(roles), MatchType::Any).build(),
			ObjectMatchRule::builder().roles(&roles, MatchType::Any).build(),
		);
	}
}
