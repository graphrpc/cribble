use super::*;

#[test]
fn oids_and_sql_names_match_postgres() {
  let table = [
    (Type::Bool, 16, 1000, "bool", "bool[]"),
    (Type::Bytea, 17, 1001, "bytea", "bytea[]"),
    (Type::Int8, 20, 1016, "int8", "int8[]"),
    (Type::Text, 25, 1009, "text", "text[]"),
    (Type::Float8, 701, 1022, "float8", "float8[]"),
    (
      Type::Timestamptz,
      1184,
      1185,
      "timestamptz",
      "timestamptz[]",
    ),
    (Type::Numeric, 1700, 1231, "numeric", "numeric[]"),
    (Type::Uuid, 2950, 2951, "uuid", "uuid[]"),
  ];
  for (ty, oid, array_oid, name, array_name) in table {
    assert_eq!(ty.oid(), oid);
    assert_eq!(ty.array_oid(), array_oid);
    assert_eq!(ty.name(), name);
    assert_eq!(ty.array_name(), array_name);
    assert_eq!(Type::from_oid(oid), Some(ty));
    assert_eq!(Type::from_oid(array_oid), None);
  }
  assert_eq!(Type::from_oid(0), None);
  assert_eq!(Type::from_oid(21), None);
  assert_eq!(Type::from_oid(23), None);
  assert_eq!(Type::from_oid(1082), None);
  assert_eq!(Type::from_oid(3802), None);
  assert!(Type::Bool.is_bool());
  assert!(Type::Bytea.is_bytea());
  assert!(Type::Int8.is_int8());
  assert!(Type::Text.is_text());
  assert!(Type::Float8.is_float8());
  assert!(Type::Timestamptz.is_timestamptz());
  assert!(Type::Numeric.is_numeric());
  assert!(Type::Uuid.is_uuid());
}
