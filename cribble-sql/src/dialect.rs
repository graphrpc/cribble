use crate::sealed::Sealed;
use core::fmt;

/// The database that a text is written for.
pub trait Dialect: Sealed + Copy + Default + fmt::Debug + 'static {}

/// SQLite, from 3.41 on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Sqlite;

impl Sealed for Sqlite {}

impl Dialect for Sqlite {}
