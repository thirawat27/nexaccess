// Modified for nexaccess in 2026 (port to zbus 6, roles of a rule as bits; forked from atspi-common 0.13.0). See NOTICE.md.

use std::{borrow::Borrow, collections::HashMap, marker::PhantomData};

use serde::{Deserialize, Serialize};
use zbus::{Signature, Type};

use crate::{AtspiError, Interface, InterfaceSet, Role, RoleSet, State, StateSet};

/// Defines how an object-tree is to be traversed.
/// Used in `CollectionProxy`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[repr(u32)]
pub enum TreeTraversalType {
	/// When traversing the tree, restrict to children of the current object.
	RestrictChildren,

	/// When traversing the tree, restrict to siblings of the current object.
	RestrictSibling,

	/// Traverse the tree in order of appearance.
	#[default]
	Inorder,
}

/// Definition of match rules for accessible objects.
/// Rule(s) against which we can match an  object or a collection thereof.
///
/// # Examples
/// ```rust
/// # use zbus::MatchRule;
/// let builder = MatchRule::builder();
/// ```
///
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ObjectMatchRule {
	/// The states to look for.
	#[serde(deserialize_with = "known::states")]
	pub states: StateSet,
	/// How many of the states an object must have.
	pub states_mt: MatchType,
	/// The attributes to look for, by name.
	pub attr: HashMap<String, String>,
	/// How many of the attributes an object must have.
	pub attr_mt: MatchType,
	/// The roles to look for.
	#[serde(with = "role_bits")]
	pub roles: Vec<Role>,
	/// Whether an object must have one of the roles. It has only one, so [`MatchType::All`] finds
	/// nothing if there are several.
	pub roles_mt: MatchType,
	/// The interfaces to look for.
	#[serde(deserialize_with = "known::interfaces")]
	pub ifaces: InterfaceSet,
	/// How many of the interfaces an object must have.
	pub ifaces_mt: MatchType,
	/// Whether to find the objects that do not match instead.
	pub invert: bool,
	// Private phantom, gets compiled away.
	// Here to ensure the builder is the only route to obtain a `MatchRule`
	#[serde(skip)]
	_marker: std::marker::PhantomData<()>,
}

/// The roles of a rule are a set of bits on the bus, 32 to a number, not a list of role numbers.
/// libatspi writes and reads them that way.
mod role_bits {
	use super::Role;
	use serde::{de::Error, Deserialize, Deserializer, Serialize, Serializer};

	/// As many numbers as libatspi sends.
	const MIN_WORDS: usize = 4;

	pub(super) fn serialize<S: Serializer>(
		roles: &[Role],
		serializer: S,
	) -> Result<S::Ok, S::Error> {
		let mut words = vec![0u32; MIN_WORDS];
		for role in roles {
			let bit = *role as usize;
			if words.len() <= bit / 32 {
				words.resize(bit / 32 + 1, 0);
			}
			words[bit / 32] |= 1 << (bit % 32);
		}
		let words: Vec<i32> = words.into_iter().map(u32::cast_signed).collect();
		words.serialize(serializer)
	}

	pub(super) fn deserialize<'de, D: Deserializer<'de>>(
		deserializer: D,
	) -> Result<Vec<Role>, D::Error> {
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

/// What a rule asks for must be known. Elsewhere a state or an interface that is not is left out,
/// but a rule without it would find objects that nobody asked for.
mod known {
	use super::{Interface, InterfaceSet, StateSet};
	use serde::{de::Error, Deserialize, Deserializer};

	pub(super) fn states<'de, D: Deserializer<'de>>(deserializer: D) -> Result<StateSet, D::Error> {
		let bits = crate::state::deserialize_bits(deserializer)?;
		StateSet::from_bits(bits).map_err(|_| D::Error::custom("invalid state"))
	}

	pub(super) fn interfaces<'de, D: Deserializer<'de>>(
		deserializer: D,
	) -> Result<InterfaceSet, D::Error> {
		#[derive(Deserialize)]
		#[serde(rename = "InterfaceSet")]
		struct Interfaces(Vec<Interface>);

		Interfaces::deserialize(deserializer).map(|interfaces| interfaces.0.into_iter().collect())
	}
}

/// !!! WARNING !!! :
///
/// State and Role are defined as u32 in Accessible.xml but as i32 in Collection.xml
///
/// The signature on `StateSet` is defined inconsistently in the XMLs:
///
/// - `Accessible.xml`: `GetState type="au"`
/// - `Collection.xml`: `GetMatches` argument `name="rule" type="(aiia{ss}iaiiasib)"`
///
/// The latter starts with ai, which is a signature for an array of signed ints i32.
///
/// <https://gitlab.gnome.org/federico/at-spi2-core/-/commit/4885efedeef71e0df8210622771a0b1bb10e194d>
impl Type for ObjectMatchRule {
	const SIGNATURE: &'static Signature = &Signature::static_structure(&[
		<Vec<i32>>::SIGNATURE,
		&Signature::I32,
		<HashMap<&str, &str>>::SIGNATURE,
		&Signature::I32,
		<Vec<i32>>::SIGNATURE,
		&Signature::I32,
		<Vec<&str>>::SIGNATURE,
		&Signature::I32,
		&Signature::Bool,
	]);
}

impl ObjectMatchRule {
	/// Create a new `MatchRuleBuilder`
	#[must_use]
	pub fn builder() -> ObjectMatchRuleBuilder {
		ObjectMatchRuleBuilder::default()
	}
}

/// The 'builder' type for `MatchRule`.
/// Use its methods to set match criteria.
#[derive(Debug, Clone, Default)]
pub struct ObjectMatchRuleBuilder {
	states: StateSet,
	states_mt: MatchType,
	attr: HashMap<String, String>,
	attr_mt: MatchType,
	roles: Vec<Role>,
	roles_mt: MatchType,
	ifaces: InterfaceSet,
	ifaces_mt: MatchType,
	invert: bool,
}

impl ObjectMatchRuleBuilder {
	/// Insert a `StateSet` to the builder
	#[must_use]
	pub fn states<I>(mut self, states: I, mt: MatchType) -> Self
	where
		I: IntoIterator,
		I::Item: Borrow<State>,
	{
		self.states = states.into_iter().map(|state| *state.borrow()).collect();
		self.states_mt = mt;
		self
	}

	/// Insert a map of attributes
	#[must_use]
	pub fn attributes(mut self, attributes: HashMap<String, String>, mt: MatchType) -> Self {
		self.attr = attributes;
		self.attr_mt = mt;
		self
	}

	/// Insert a slice of `Role`s
	#[must_use]
	pub fn roles(mut self, roles: &[Role], mt: MatchType) -> Self {
		self.roles = roles.into();
		self.roles_mt = mt;
		self
	}

	/// Insert a [`RoleSet`]
	#[must_use]
	pub fn role_set(mut self, roles: RoleSet, mt: MatchType) -> Self {
		self.roles = roles.iter().collect();
		self.roles_mt = mt;
		self
	}

	/// Insert an `InterfaceSet` from a collection of `Interface`s
	#[must_use]
	pub fn interfaces<I>(mut self, interfaces: I, mt: MatchType) -> Self
	where
		I: IntoIterator,
		I::Item: Borrow<Interface>,
	{
		self.ifaces = interfaces.into_iter().map(|iface| *iface.borrow()).collect();
		self.ifaces_mt = mt;
		self
	}

	/// Sets the inversion of the `MatchRule`, defaults to `false`, no inversion.
	#[must_use]
	pub fn invert(mut self, invert: bool) -> Self {
		self.invert = invert;
		self
	}

	/// Builds the [`ObjectMatchRule`]
	///
	/// [`ObjectMatchRule``]: crate::object_match::ObjectMatchRule
	#[must_use]
	pub fn build(self) -> ObjectMatchRule {
		ObjectMatchRule {
			states: self.states,
			states_mt: self.states_mt,
			attr: self.attr,
			attr_mt: self.attr_mt,
			roles: self.roles,
			roles_mt: self.roles_mt,
			ifaces: self.ifaces,
			ifaces_mt: self.ifaces_mt,
			invert: self.invert,
			_marker: PhantomData,
		}
	}
}

/// Enumeration used by [`ObjectMatchRule`] to specify how to interpret [`ObjectRef`] objects.
///
/// [`ObjectRef`]: crate::object_ref::ObjectRef
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type, Default)]
// Without this, reading one from the bus fails: serde looks for the name of a variant.
#[serde(try_from = "i32")]
#[repr(i32)]
pub enum MatchType {
	#[default]
	/// Invalidates match criterion. Meanting: the search of this property will not be performed.
	Invalid,

	/// All of the criteria must be met.
	All,

	/// Any of the criteria must criteria must be met.
	Any,

	/// None of the criteria must be met.
	NA,

	/// Same as [`Self::All`] if the criterion item is non-empty - All of the criteria must be met.
	/// For empty criteria this rule requires the returned value to also have empty set.
	Empty,
}

impl TryFrom<i32> for MatchType {
	type Error = AtspiError;

	fn try_from(value: i32) -> Result<Self, Self::Error> {
		Ok(match value {
			0 => Self::Invalid,
			1 => Self::All,
			2 => Self::Any,
			3 => Self::NA,
			4 => Self::Empty,
			_ => return Err(AtspiError::Conversion("unknown match type")),
		})
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[repr(u32)]
/// Enumeration used by interface `CollectionProxy` to specify the way [`ObjectRef`]
/// objects should be sorted.
///
/// # Note
///
/// Only `Canonical` and `ReverseCanonical` are currently implemented in the known implementation of `Collection`.
///
/// see: [issue 140. "Are all the AtspiCollectionSortOrder types really a thing?"](https://gitlab.gnome.org/GNOME/at-spi2-core/-/issues/140)
///
/// [`ObjectRef`]: crate::object_ref::ObjectRef
pub enum SortOrder {
	/// Invalid sort order
	///
	/// Unimplemented
	Invalid,

	/// Canonical sort order
	Canonical,

	/// Flow sort order
	///
	/// Unimplemented
	Flow,

	/// Tab sort order
	///
	/// Unimplemented
	Tab,

	/// Reverse canonical sort order
	ReverseCanonical,

	/// Reverse flow sort order
	///
	/// Unimplemented
	ReverseFlow,

	/// Reverse tab sort order
	///
	/// Unimplemented
	ReverseTab,
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{SortOrder, State};
	use std::str::FromStr;
	use zbus_lockstep::method_args_signature;

	#[test]
	fn validate_match_rule_signature() {
		let signature = method_args_signature!(member: "GetMatchesTo", interface: "org.a11y.atspi.Collection", argument: "rule");
		assert_eq!(*<ObjectMatchRule as Type>::SIGNATURE, signature);
	}

	#[test]
	fn validate_match_type_signature() {
		let rule_signature = method_args_signature!(member: "GetMatchesTo", interface: "org.a11y.atspi.Collection", argument: "rule");
		// The match type signature is the fourth element in the signature
		let match_type_signature_str = rule_signature.to_string();
		let match_type_signature = Signature::from_str(&match_type_signature_str.as_str()[3..4])
			.expect("Valid signature pattern");
		assert_eq!(*<MatchType as Type>::SIGNATURE, match_type_signature);
	}

	#[test]
	fn validate_tree_traversal_type_signature() {
		let signature = method_args_signature!(member: "GetMatchesTo", interface: "org.a11y.atspi.Collection", argument: "tree");
		assert_eq!(*<TreeTraversalType as Type>::SIGNATURE, signature);
	}

	#[test]
	fn validate_sort_order_signature() {
		let signature = method_args_signature!(member: "GetMatches", interface: "org.a11y.atspi.Collection", argument: "sortby");
		assert_eq!(*<SortOrder as Type>::SIGNATURE, signature);
	}

	#[test]
	fn roles_are_bits_on_the_bus() {
		use zbus::wire::{serialized::Context, to_bytes, LE};

		// 83 is the number of the last one: bit 19 of the third word.
		let rule =
			ObjectMatchRule::builder().roles(&[Role::Alert, Role::Heading], MatchType::Any).build();
		let encoded = to_bytes(Context::new(LE, 0), &rule).unwrap();
		let (raw, _) = encoded
			.deserialize::<(
				Vec<i32>,
				i32,
				HashMap<String, String>,
				i32,
				Vec<i32>,
				i32,
				Vec<String>,
				i32,
				bool,
			)>()
			.unwrap();
		assert_eq!(raw.4, [1 << 2, 0, 1 << 19, 0]);
		assert_eq!(raw.5, 2);
		let (decoded, _) = encoded.deserialize::<ObjectMatchRule>().unwrap();
		assert_eq!(decoded, rule);
	}

	/// Without what is not known, a rule would find objects that nobody asked for.
	#[test]
	fn a_rule_with_something_that_is_not_known_is_an_error() {
		use zbus::wire::{serialized::Context, to_bytes, LE};

		let read = |states: [i32; 2], role: i32, interface: &str| {
			let attributes = HashMap::<String, String>::new();
			let rule = (&states[..], 1, attributes, 1, vec![role], 1, vec![interface], 1, false);
			let encoded = to_bytes(Context::new(LE, 0), &rule).unwrap();
			encoded.deserialize::<ObjectMatchRule>().map(|(rule, _)| rule)
		};
		let known = read([1 << 12, 1 << 11], 1 << 2, "org.a11y.atspi.Text").unwrap();
		assert_eq!(known.states, StateSet::new(State::Focused | State::ReadOnly));
		assert_eq!(known.roles, [Role::Alert]);
		assert_eq!(known.ifaces, InterfaceSet::new(Interface::Text));

		assert!(read([1 << 12, 1 << 12], 1 << 2, "org.a11y.atspi.Text").is_err(), "state");
		assert!(read([1 << 12, 0], 1 << 2, "org.example.New").is_err(), "interface");
	}

	#[test]
	fn create_empty_object_match_rule() {
		let rule = ObjectMatchRule::builder().build();

		assert_eq!(rule.states, StateSet::default());
		assert_eq!(rule.attr, HashMap::new());
		assert_eq!(rule.roles, Vec::new());
		assert_eq!(rule.ifaces, InterfaceSet::default());
		assert!(!rule.invert);
	}

	#[test]
	fn create_object_match_rule() {
		let rule = ObjectMatchRule::builder()
			.states(StateSet::new(State::Active), MatchType::All)
			.attributes(
				[("name".to_string(), "value".to_string())].iter().cloned().collect(),
				MatchType::Any,
			)
			.roles(&[Role::Alert], MatchType::All)
			.interfaces([Interface::Action], MatchType::Any)
			.invert(true)
			.build();

		assert_eq!(rule.states, StateSet::new(State::Active));
		assert_eq!(
			rule.attr,
			[("name".to_string(), "value".to_string())].iter().cloned().collect()
		);
		assert_eq!(rule.roles, vec![Role::Alert]);
		assert_eq!(rule.ifaces, InterfaceSet::new(Interface::Action));
		assert!(rule.invert);
	}
}
