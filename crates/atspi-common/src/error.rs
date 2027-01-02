// Modified for nexaccess in 2026 (port to zbus 6, sources of errors; forked from atspi-common 0.13.0). See NOTICE.md.

#[allow(clippy::module_name_repetitions)]
#[derive(Debug)]
#[non_exhaustive]
/// An error type that can describe atspi and `std` and different `zbus` errors.
pub enum AtspiError {
	/// Converting one type into another failure
	Conversion(&'static str),

	/// When testing on either variant, we might find the we are not interested in.
	CacheVariantMismatch,

	/// On specific types, if the event / message member does not match the Event's name.
	MemberMatch(String),

	/// On specific types, if the event / message member does not match the Event's name.
	InterfaceMatch(String),

	/// On specific types, if the kind (string variant) does not match the Event's kind.
	KindMatch(String),

	/// When an interface is not available.
	InterfaceNotAvailable(&'static str),

	/// To indicate a match or equality test on a signal body signature failed.
	SignatureMatch(String),

	/// When matching on an unknown interface
	UnknownInterface,

	/// No interface on event.
	MissingInterface,

	/// No member on event.
	MissingMember,

	/// No path on event.
	MissingPath,

	/// When matching on an unknown role
	UnknownRole(u32),

	/// No name on bus.
	MissingName,

	/// The signal that was encountered is unknown.
	UnknownSignal,

	/// Other errors.
	Owned(String),

	/// Null-reference error. This is used when an `ObjectRef` is expected to be non-null, but it is null.
	NullRef(&'static str),

	/// A `zbus` or `zbus::Fdo` error. variant.
	Zbus(String),

	/// A `zbus` wire-format or bus-name error (formerly `zvariant` and `zbus_names` errors,
	/// which zbus 6 merged into `zbus::Error`).
	Zvariant(zbus::Error),

	/// Failed to parse a string into an enum variant
	ParseError(&'static str),

	/// Failed to get the ID of a path.
	PathConversionError(ObjectPathConversionError),

	/// Std i/o error variant.
	IO(std::io::Error),

	/// Failed to convert an integer into another type of integer (usually i32 -> usize).
	IntConversionError(std::num::TryFromIntError),

	/// An infallible error; this is just something to satisfy the compiler.
	Infallible,
}

impl std::error::Error for AtspiError {
	/// The error behind this one, where there is one.
	fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
		match self {
			Self::Zvariant(e) => Some(e),
			Self::PathConversionError(e) => Some(e),
			Self::IO(e) => Some(e),
			Self::IntConversionError(e) => Some(e),
			_ => None,
		}
	}
}

impl std::fmt::Display for AtspiError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			Self::Conversion(e) => f.write_str(&format!("atspi: conversion failure: {e}")),
			Self::MemberMatch(e) => {
				f.write_str("atspi: member mismatch in conversion: ")?;
				e.fmt(f)
			}
			Self::InterfaceMatch(e) => {
				f.write_str("atspi: interface mismatch in conversion: ")?;
				e.fmt(f)
			}
			Self::KindMatch(e) => {
				f.write_str(format!("atspi: kind mismatch in conversion: {e}").as_str())
			}
			Self::SignatureMatch(e) => {
				f.write_str(format!("atspi: body signature mismatch in conversion: {e:?}").as_str())
			}
			Self::InterfaceNotAvailable(e) => {
				f.write_str(format!("atspi: interface not available: {e}").as_str())
			}
			Self::UnknownInterface => f.write_str("Unknown interface."),
			Self::MissingInterface => f.write_str("Missing interface."),
			Self::MissingMember => f.write_str("Missing member."),
			Self::MissingPath => f.write_str("Missing path."),
			Self::UnknownRole(e) => {
				f.write_str("atspi: Unknown role: ")?;
				e.fmt(f)
			}
			Self::UnknownSignal => f.write_str("atspi: Unknown signal"),
			Self::CacheVariantMismatch => f.write_str("atspi: Cache variant mismatch"),
			Self::Owned(e) => {
				f.write_str("atspi: other error: ")?;
				e.fmt(f)
			}
			Self::NullRef(e) => {
				f.write_str("atspi: null reference: ")?;
				f.write_str(e)
			}
			Self::Zbus(e) => {
				f.write_str("ZBus Error: ")?;
				e.fmt(f)
			}
			Self::Zvariant(e) => {
				f.write_str("Zvariant error: ")?;
				e.fmt(f)
			}
			Self::ParseError(e) => f.write_str(e),
			Self::PathConversionError(e) => {
				f.write_str("ID cannot be extracted from the path: ")?;
				e.fmt(f)
			}
			Self::IO(e) => {
				f.write_str("std IO Error: ")?;
				e.fmt(f)
			}
			Self::IntConversionError(e) => {
				f.write_str("Integer conversion error: ")?;
				e.fmt(f)
			}
			Self::MissingName => f.write_str("Missing name for a bus."),
			Self::Infallible => {
				f.write_str("Infallible; only to trick the compiler. This should never happen.")
			}
		}
	}
}

impl From<std::convert::Infallible> for AtspiError {
	fn from(_e: std::convert::Infallible) -> Self {
		Self::Infallible
	}
}
impl From<std::num::TryFromIntError> for AtspiError {
	fn from(e: std::num::TryFromIntError) -> Self {
		Self::IntConversionError(e)
	}
}

#[cfg(feature = "zbus")]
impl From<zbus::fdo::Error> for AtspiError {
	fn from(e: zbus::fdo::Error) -> Self {
		Self::Zbus(format!("{e:?}"))
	}
}

impl From<zbus::Error> for AtspiError {
	fn from(e: zbus::Error) -> Self {
		Self::Zvariant(e)
	}
}

impl From<std::io::Error> for AtspiError {
	fn from(e: std::io::Error) -> Self {
		Self::IO(e)
	}
}

impl From<ObjectPathConversionError> for AtspiError {
	fn from(e: ObjectPathConversionError) -> AtspiError {
		Self::PathConversionError(e)
	}
}

/// Why no number could be read from the end of an object path.
#[allow(clippy::module_name_repetitions)]
#[derive(Clone, Debug)]
pub enum ObjectPathConversionError {
	/// The path does not have one.
	NoIdAvailable,
	/// What is there is not a number.
	ParseError(<i64 as std::str::FromStr>::Err),
}
impl std::fmt::Display for ObjectPathConversionError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			Self::NoIdAvailable => f.write_str("No ID available in the path."),
			Self::ParseError(e) => {
				f.write_str("Failure to parse: ")?;
				e.fmt(f)
			}
		}
	}
}
impl std::error::Error for ObjectPathConversionError {
	fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
		match self {
			Self::NoIdAvailable => None,
			Self::ParseError(e) => Some(e),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::{AtspiError, ObjectPathConversionError};
	use std::error::Error;

	#[test]
	fn the_error_behind_an_error_is_its_source() {
		let io = AtspiError::from(std::io::Error::other("broken pipe"));
		assert_eq!(io.source().unwrap().to_string(), "broken pipe");

		let parse = "x".parse::<i64>().unwrap_err();
		let path = AtspiError::from(ObjectPathConversionError::ParseError(parse.clone()));
		assert_eq!(path.source().unwrap().source().unwrap().to_string(), parse.to_string());

		let int = AtspiError::from(u8::try_from(300).unwrap_err());
		assert!(int.source().is_some());
		assert!(AtspiError::from(zbus::Error::InvalidReply).source().is_some());
		assert!(AtspiError::MissingName.source().is_none());
	}
}
