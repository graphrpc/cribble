use super::*;
use cribble::NumberBuf;
use std::{
  alloc::Global,
  env, format, fs,
  path::PathBuf,
  string::{String, ToString},
  vec,
  vec::Vec,
};

const COPY_SIGNATURE: &[u8; 11] = b"PGCOPY\n\xff\r\n\0";

struct CopyRow {
  id: i64,
  c_bool: Option<bool>,
  c_bytea: Option<Vec<u8>>,
  c_int8: Option<i64>,
  c_text: Option<&'static str>,
  c_float8: Option<f64>,
  c_timestamptz: Option<i64>,
  c_numeric: Option<String>,
  c_uuid: Option<[u8; 16]>,
  a_bool: Option<Vec<Option<bool>>>,
  a_bytea: Option<Vec<Option<Vec<u8>>>>,
  a_int8: Option<Vec<Option<i64>>>,
  a_text: Option<Vec<Option<&'static str>>>,
  a_float8: Option<Vec<Option<f64>>>,
  a_timestamptz: Option<Vec<Option<i64>>>,
  a_numeric: Option<Vec<Option<String>>>,
  a_uuid: Option<Vec<Option<[u8; 16]>>>,
}

fn fixture_rows() -> Vec<CopyRow> {
  let wide_50 = format!("-{}.{}", "1234567890".repeat(5), "0050");
  let wide_500 = format!("{}.{}", "9".repeat(460), "0123456789".repeat(4));
  let wide_5000 = format!("1{}", "0".repeat(4999));

  vec![
    // Row 1: all nulls
    CopyRow {
      id: 1,
      c_bool: None,
      c_bytea: None,
      c_int8: None,
      c_text: None,
      c_float8: None,
      c_timestamptz: None,
      c_numeric: None,
      c_uuid: None,
      a_bool: None,
      a_bytea: None,
      a_int8: None,
      a_text: None,
      a_float8: None,
      a_timestamptz: None,
      a_numeric: None,
      a_uuid: None,
    },
    // Row 2: empty values and empty arrays
    CopyRow {
      id: 2,
      c_bool: Some(false),
      c_bytea: Some(vec![]),
      c_int8: Some(0),
      c_text: Some(""),
      c_float8: Some(0.0),
      c_timestamptz: Some(0),
      c_numeric: Some("0".to_string()),
      c_uuid: Some([0u8; 16]),
      a_bool: Some(vec![]),
      a_bytea: Some(vec![]),
      a_int8: Some(vec![]),
      a_text: Some(vec![]),
      a_float8: Some(vec![]),
      a_timestamptz: Some(vec![]),
      a_numeric: Some(vec![]),
      a_uuid: Some(vec![]),
    },
    // Row 3: lower bounds, negatives, nulls inside arrays, special characters, scales
    CopyRow {
      id: 3,
      c_bool: Some(true),
      c_bytea: Some(vec![0x00, 0x01, 0x7f, 0x80, 0xff]),
      c_int8: Some(i64::MIN),
      c_text: Some("hello 'world' \"quoted\" \\ café \u{10FFFF}"),
      c_float8: Some(f64::NEG_INFINITY),
      c_timestamptz: Some(-210_866_803_200_000_000),
      c_numeric: Some("-0.00000001".to_string()),
      c_uuid: Some([
        0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0xfe, 0xdc, 0xba, 0x98, 0x76, 0x54, 0x32,
        0x10,
      ]),
      a_bool: Some(vec![Some(true), None, Some(false)]),
      a_bytea: Some(vec![Some(vec![]), None, Some(vec![0x00, 0xff])]),
      a_int8: Some(vec![Some(1), None, Some(2)]),
      a_text: Some(vec![Some(""), None, Some("a,b\"c\\d"), Some("NULL")]),
      a_float8: Some(vec![
        Some(-0.0),
        None,
        Some(1.25),
        Some(f64::INFINITY),
        Some(f64::NAN),
      ]),
      a_timestamptz: Some(vec![
        Some(-210_866_803_200_000_000),
        None,
        Some(0),
        Some(946_684_800_000_001),
        Some(i64::MAX),
      ]),
      a_numeric: Some(vec![
        Some("0.00".to_string()),
        None,
        Some("1.5".to_string()),
        Some("1.50".to_string()),
        Some("64250.5".to_string()),
        Some(wide_50.clone()),
      ]),
      a_uuid: Some(vec![Some([0xaa; 16]), None, Some([0x55; 16])]),
    },
    // Row 4: upper bounds, NaN float, wide numeric
    CopyRow {
      id: 4,
      c_bool: Some(true),
      c_bytea: Some(vec![0xde, 0xad, 0xbe, 0xef]),
      c_int8: Some(i64::MAX),
      c_text: Some("line1\nline2\ttab"),
      c_float8: Some(f64::NAN),
      c_timestamptz: Some(i64::MAX),
      c_numeric: Some(wide_500.clone()),
      c_uuid: Some([0xff; 16]),
      a_bool: Some(vec![Some(false)]),
      a_bytea: Some(vec![Some(vec![0x42])]),
      a_int8: Some(vec![Some(i64::MIN), Some(0), Some(i64::MAX)]),
      a_text: Some(vec![Some("plain")]),
      a_float8: Some(vec![Some(5e-324), Some(-3.5)]),
      a_timestamptz: Some(vec![Some(-1), Some(1)]),
      a_numeric: Some(vec![
        Some("12345678.9".to_string()),
        Some("100000000".to_string()),
        Some("0.0001".to_string()),
        Some("-170141183460469231731687303715884105728".to_string()),
        Some(wide_5000),
      ]),
      a_uuid: Some(vec![Some([0x00; 16])]),
    },
    // Row 5: 0.00 scale preservation and 2000-01-01 + 1us
    CopyRow {
      id: 5,
      c_bool: Some(false),
      c_bytea: Some(vec![0x00]),
      c_int8: Some(-1),
      c_text: Some("éÉ"),
      c_float8: Some(f64::INFINITY),
      c_timestamptz: Some(946_684_800_000_001),
      c_numeric: Some("0.00".to_string()),
      c_uuid: Some([
        0x10, 0x20, 0x30, 0x40, 0x50, 0x60, 0x70, 0x80, 0x90, 0xa0, 0xb0, 0xc0, 0xd0, 0xe0, 0xf0,
        0x01,
      ]),
      a_bool: Some(vec![None, None]),
      a_bytea: Some(vec![None]),
      a_int8: Some(vec![None]),
      a_text: Some(vec![None]),
      a_float8: Some(vec![None]),
      a_timestamptz: Some(vec![None]),
      a_numeric: Some(vec![None]),
      a_uuid: Some(vec![None]),
    },
  ]
}

fn push_copy_field(
  buf: &mut Vec<u8>,
  present: bool,
  write: impl FnOnce(&mut Vec<u8>) -> Result<(), WriteError>,
) {
  if !present {
    buf.extend_from_slice(&(-1i32).to_be_bytes());
    return;
  }
  let len_pos = buf.len();
  buf.extend_from_slice(&[0; 4]);
  let start = buf.len();
  write(buf).unwrap();
  let len = i32::try_from(buf.len() - start).unwrap();
  buf[len_pos..start].copy_from_slice(&len.to_be_bytes());
}

fn write_array_field<T>(
  buf: &mut Vec<u8>,
  ty: Type,
  items: Option<&[Option<T>]>,
  mut write_item: impl FnMut(&T, &mut Vec<u8>) -> Result<(), WriteError>,
) {
  push_copy_field(buf, items.is_some(), |out| {
    let mut w = ArrayWriter::begin(ty, out)?;
    for item in items.unwrap() {
      match item {
        Some(v) => w.push_with(|elem_out| write_item(v, elem_out))?,
        None => w.push_null()?,
      }
    }
    w.finish();
    Ok(())
  });
}

fn sql_quote(s: &str) -> String {
  format!("'{}'", s.replace('\'', "''"))
}

fn sql_bytea(b: &[u8]) -> String {
  let mut hex = String::with_capacity(b.len() * 2 + 12);
  hex.push_str("'\\x");
  for &byte in b {
    hex.push_str(&format!("{byte:02x}"));
  }
  hex.push_str("'::bytea");
  hex
}

fn sql_uuid(u: [u8; 16]) -> String {
  format!(
    "'{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}'::uuid",
    u[0],
    u[1],
    u[2],
    u[3],
    u[4],
    u[5],
    u[6],
    u[7],
    u[8],
    u[9],
    u[10],
    u[11],
    u[12],
    u[13],
    u[14],
    u[15]
  )
}

fn sql_float8(v: f64) -> String {
  if v.is_nan() {
    "'NaN'::float8".to_string()
  } else if v.is_infinite() {
    if v.is_sign_positive() {
      "'Infinity'::float8".to_string()
    } else {
      "'-Infinity'::float8".to_string()
    }
  } else if v == 0.0 && v.is_sign_negative() {
    "'-0.0'::float8".to_string()
  } else {
    format!("'{v}'::float8")
  }
}

fn sql_timestamptz(us: i64) -> String {
  let days = us.div_euclid(86_400_000_000);
  let rem = us.rem_euclid(86_400_000_000);
  let hh = rem / 3_600_000_000;
  let mm = (rem / 60_000_000) % 60;
  let ss = (rem / 1_000_000) % 60;
  let ff = rem % 1_000_000;

  let z = days + 719_468;
  let era = z.div_euclid(146_097);
  let doe = z.rem_euclid(146_097);
  let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
  let y = yoe + era * 400;
  let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
  let mp = (5 * doy + 2) / 153;
  let d = doy - (153 * mp + 2) / 5 + 1;
  let m = if mp < 10 { mp + 3 } else { mp - 9 };
  let year = if m <= 2 { y + 1 } else { y };

  if year <= 0 {
    let bc_year = 1 - year;
    format!("'{bc_year:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02}.{ff:06}+00 BC'::timestamptz")
  } else {
    format!("'{year:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02}.{ff:06}+00'::timestamptz")
  }
}

fn sql_opt<T>(opt: Option<T>, render: impl FnOnce(T) -> String) -> String {
  match opt {
    Some(v) => render(v),
    None => "NULL".to_string(),
  }
}

fn sql_array<T>(
  opt: Option<&[Option<T>]>,
  ty: &str,
  mut render: impl FnMut(&T) -> String,
) -> String {
  match opt {
    None => format!("NULL::{ty}[]"),
    Some([]) => format!("ARRAY[]::{ty}[]"),
    Some(items) => {
      let mut out = String::from("ARRAY[");
      for (i, item) in items.iter().enumerate() {
        if i > 0 {
          out.push_str(", ");
        }
        match item {
          Some(v) => out.push_str(&render(v)),
          None => out.push_str(&format!("NULL::{ty}")),
        }
      }
      out.push_str(&format!("]::{ty}[]"));
      out
    }
  }
}

fn copy_dir() -> PathBuf {
  PathBuf::from(env::var("CRIBBLE_PG_COPY_DIR").expect("CRIBBLE_PG_COPY_DIR must be set"))
}

fn write_binary_fixture(rows: &[CopyRow]) -> Vec<u8> {
  let mut buf = Vec::new();
  buf.extend_from_slice(COPY_SIGNATURE);
  buf.extend_from_slice(&0u32.to_be_bytes());
  buf.extend_from_slice(&0u32.to_be_bytes());

  for row in rows {
    buf.extend_from_slice(&17i16.to_be_bytes());
    push_copy_field(&mut buf, true, |out| write_int8(row.id, out));
    push_copy_field(&mut buf, row.c_bool.is_some(), |out| {
      write_bool(row.c_bool.unwrap(), out)
    });
    push_copy_field(&mut buf, row.c_bytea.is_some(), |out| {
      write_bytea(row.c_bytea.as_deref().unwrap(), out)
    });
    push_copy_field(&mut buf, row.c_int8.is_some(), |out| {
      write_int8(row.c_int8.unwrap(), out)
    });
    push_copy_field(&mut buf, row.c_text.is_some(), |out| {
      write_text(row.c_text.unwrap(), out)
    });
    push_copy_field(&mut buf, row.c_float8.is_some(), |out| {
      write_float8(row.c_float8.unwrap(), out)
    });
    push_copy_field(&mut buf, row.c_timestamptz.is_some(), |out| {
      write_timestamptz(row.c_timestamptz.unwrap(), out)
    });
    push_copy_field(&mut buf, row.c_numeric.is_some(), |out| {
      let n = NumberBuf::parse(row.c_numeric.as_deref().unwrap(), u32::MAX).unwrap();
      write_numeric(n.as_number(), out)
    });
    push_copy_field(&mut buf, row.c_uuid.is_some(), |out| {
      write_uuid(row.c_uuid.unwrap(), out)
    });

    write_array_field(&mut buf, Type::Bool, row.a_bool.as_deref(), |&v, out| {
      write_bool(v, out)
    });
    write_array_field(&mut buf, Type::Bytea, row.a_bytea.as_deref(), |v, out| {
      write_bytea(v, out)
    });
    write_array_field(&mut buf, Type::Int8, row.a_int8.as_deref(), |&v, out| {
      write_int8(v, out)
    });
    write_array_field(&mut buf, Type::Text, row.a_text.as_deref(), |&v, out| {
      write_text(v, out)
    });
    write_array_field(
      &mut buf,
      Type::Float8,
      row.a_float8.as_deref(),
      |&v, out| write_float8(v, out),
    );
    write_array_field(
      &mut buf,
      Type::Timestamptz,
      row.a_timestamptz.as_deref(),
      |&v, out| write_timestamptz(v, out),
    );
    write_array_field(
      &mut buf,
      Type::Numeric,
      row.a_numeric.as_deref(),
      |v, out| {
        let n = NumberBuf::parse(v, u32::MAX).unwrap();
        write_numeric(n.as_number(), out)
      },
    );
    write_array_field(&mut buf, Type::Uuid, row.a_uuid.as_deref(), |&v, out| {
      write_uuid(v, out)
    });
  }

  buf.extend_from_slice(&(-1i16).to_be_bytes());
  buf
}

fn parse_copy_binary(bytes: &[u8]) -> Vec<Vec<Option<&[u8]>>> {
  assert!(bytes.len() >= 19, "COPY binary file shorter than header");
  assert_eq!(&bytes[..11], COPY_SIGNATURE, "bad COPY signature");
  let flags = u32::from_be_bytes(bytes[11..15].try_into().unwrap());
  assert_eq!(flags, 0, "unexpected COPY flags");
  let ext_len = u32::from_be_bytes(bytes[15..19].try_into().unwrap()) as usize;
  let mut rest = &bytes[19 + ext_len..];
  let mut rows = Vec::new();
  loop {
    let (&ncols_bytes, after) = rest.split_first_chunk::<2>().expect("missing tuple header");
    let ncols = i16::from_be_bytes(ncols_bytes);
    rest = after;
    if ncols == -1 {
      assert!(rest.is_empty(), "trailing bytes after COPY trailer");
      break;
    }
    assert!(ncols >= 0, "negative column count: {ncols}");
    let mut row = Vec::with_capacity(ncols as usize);
    for _ in 0..(ncols as usize) {
      let (&len_bytes, after_len) = rest.split_first_chunk::<4>().expect("missing field len");
      let len = i32::from_be_bytes(len_bytes);
      if len == -1 {
        row.push(None);
        rest = after_len;
      } else {
        let len = usize::try_from(len).expect("negative field len");
        let (field, next) = after_len.split_at(len);
        row.push(Some(field));
        rest = next;
      }
    }
    rows.push(row);
  }
  rows
}

/// Writes `in.bin` (COPY binary) and `verify.sql` into `CRIBBLE_PG_COPY_DIR` for `psql` to load,
/// compare against text values, and dump back as `out.bin` and `special.bin`.
#[test]
#[ignore = "runs with a live PostgreSQL server via CRIBBLE_PG_COPY_DIR"]
fn pg_copy_write() {
  let dir = copy_dir();
  let rows = fixture_rows();
  let bin = write_binary_fixture(&rows);
  fs::write(dir.join("in.bin"), &bin).unwrap();

  let mut sql = String::new();
  sql.push_str("\\set ON_ERROR_STOP on\n");
  sql.push_str("SET TimeZone = 'UTC';\n");
  sql.push_str("SET client_encoding = 'UTF8';\n");
  sql.push_str("SET extra_float_digits = 3;\n");
  sql.push_str(
    "CREATE TEMP TABLE from_bin (\n\
       id int8 NOT NULL,\n\
       c_bool bool,\n\
       c_bytea bytea,\n\
       c_int8 int8,\n\
       c_text text,\n\
       c_float8 float8,\n\
       c_timestamptz timestamptz,\n\
       c_numeric numeric,\n\
       c_uuid uuid,\n\
       a_bool bool[],\n\
       a_bytea bytea[],\n\
       a_int8 int8[],\n\
       a_text text[],\n\
       a_float8 float8[],\n\
       a_timestamptz timestamptz[],\n\
       a_numeric numeric[],\n\
       a_uuid uuid[]\n\
     );\n",
  );
  sql.push_str("CREATE TEMP TABLE from_text (LIKE from_bin);\n");
  sql.push_str("\\copy from_bin FROM 'in.bin' (FORMAT binary)\n");

  for row in &rows {
    let cols = [
      format!("'{}'::int8", row.id),
      sql_opt(row.c_bool, |b| format!("{b}::bool")),
      sql_opt(row.c_bytea.as_deref(), sql_bytea),
      sql_opt(row.c_int8, |v| format!("'{v}'::int8")),
      sql_opt(row.c_text, |s| format!("{}::text", sql_quote(s))),
      sql_opt(row.c_float8, sql_float8),
      sql_opt(row.c_timestamptz, sql_timestamptz),
      sql_opt(row.c_numeric.as_deref(), |s| format!("'{s}'::numeric")),
      sql_opt(row.c_uuid, sql_uuid),
      sql_array(row.a_bool.as_deref(), "bool", |&b| format!("{b}::bool")),
      sql_array(row.a_bytea.as_deref(), "bytea", |b| sql_bytea(b)),
      sql_array(row.a_int8.as_deref(), "int8", |&v| format!("'{v}'::int8")),
      sql_array(row.a_text.as_deref(), "text", |&s| {
        format!("{}::text", sql_quote(s))
      }),
      sql_array(row.a_float8.as_deref(), "float8", |&v| sql_float8(v)),
      sql_array(row.a_timestamptz.as_deref(), "timestamptz", |&v| {
        sql_timestamptz(v)
      }),
      sql_array(row.a_numeric.as_deref(), "numeric", |s| {
        format!("'{s}'::numeric")
      }),
      sql_array(row.a_uuid.as_deref(), "uuid", |&u| sql_uuid(u)),
    ];
    sql.push_str("INSERT INTO from_text VALUES (");
    sql.push_str(&cols.join(", "));
    sql.push_str(");\n");
  }

  // Verify exact row count, every column value equality, and exact numeric display scale equality.
  sql.push_str(
    "DO $$\n\
     DECLARE\n\
       bin_count int;\n\
       txt_count int;\n\
       mismatch_count int;\n\
     BEGIN\n\
       SELECT count(*) INTO bin_count FROM from_bin;\n\
       SELECT count(*) INTO txt_count FROM from_text;\n\
       IF bin_count <> txt_count THEN\n\
         RAISE EXCEPTION 'row count mismatch: % vs %', bin_count, txt_count;\n\
       END IF;\n\
       SELECT count(*) INTO mismatch_count\n\
       FROM from_bin b FULL OUTER JOIN from_text t USING (id)\n\
       WHERE b.id IS NULL OR t.id IS NULL\n\
          OR b.c_bool IS DISTINCT FROM t.c_bool\n\
          OR b.c_bytea IS DISTINCT FROM t.c_bytea\n\
          OR b.c_int8 IS DISTINCT FROM t.c_int8\n\
          OR b.c_text IS DISTINCT FROM t.c_text\n\
          OR b.c_float8 IS DISTINCT FROM t.c_float8\n\
          OR b.c_timestamptz IS DISTINCT FROM t.c_timestamptz\n\
          OR b.c_numeric IS DISTINCT FROM t.c_numeric\n\
          OR b.c_numeric::text IS DISTINCT FROM t.c_numeric::text\n\
          OR b.c_uuid IS DISTINCT FROM t.c_uuid\n\
          OR b.a_bool IS DISTINCT FROM t.a_bool\n\
          OR b.a_bytea IS DISTINCT FROM t.a_bytea\n\
          OR b.a_int8 IS DISTINCT FROM t.a_int8\n\
          OR b.a_text IS DISTINCT FROM t.a_text\n\
          OR b.a_float8 IS DISTINCT FROM t.a_float8\n\
          OR b.a_timestamptz IS DISTINCT FROM t.a_timestamptz\n\
          OR b.a_numeric IS DISTINCT FROM t.a_numeric\n\
          OR b.a_numeric::text IS DISTINCT FROM t.a_numeric::text\n\
          OR b.a_uuid IS DISTINCT FROM t.a_uuid;\n\
       IF mismatch_count <> 0 THEN\n\
         RAISE EXCEPTION 'found % mismatched rows', mismatch_count;\n\
       END IF;\n\
     END $$;\n",
  );

  // Verify OIDs match pg_type on this server.
  sql.push_str(
    "DO $$\n\
     DECLARE\n\
       bad int;\n\
     BEGIN\n\
       SELECT count(*) INTO bad\n\
       FROM (VALUES\n\
         (16::oid, 1000::oid, 'bool'),\n\
         (17::oid, 1001::oid, 'bytea'),\n\
         (20::oid, 1016::oid, 'int8'),\n\
         (25::oid, 1009::oid, 'text'),\n\
         (701::oid, 1022::oid, 'float8'),\n\
         (1184::oid, 1185::oid, 'timestamptz'),\n\
         (1700::oid, 1231::oid, 'numeric'),\n\
         (2950::oid, 2951::oid, 'uuid')\n\
       ) AS expected(oid, typarray, typname)\n\
       LEFT JOIN pg_catalog.pg_type pt\n\
         ON pt.oid = expected.oid\n\
        AND pt.typarray = expected.typarray\n\
        AND pt.typname = expected.typname\n\
       WHERE pt.oid IS NULL;\n\
       IF bad <> 0 THEN\n\
         RAISE EXCEPTION 'pg_type OID mismatch count: %', bad;\n\
       END IF;\n\
     END $$;\n",
  );

  sql.push_str("\\copy (SELECT * FROM from_bin ORDER BY id) TO 'out.bin' (FORMAT binary)\n");
  sql.push_str(
    "\\copy (SELECT 'NaN'::numeric, 'Infinity'::numeric, '-Infinity'::numeric, 'infinity'::timestamptz, '-infinity'::timestamptz, '294276-12-31 23:59:59.999999+00'::timestamptz, '[0:2]={10,20,30}'::int8[], '{{1,2},{3,4}}'::int8[]) TO 'special.bin' (FORMAT binary)\n",
  );

  fs::write(dir.join("verify.sql"), sql).unwrap();
}

/// Reads `out.bin` and `special.bin` produced by PostgreSQL in `CRIBBLE_PG_COPY_DIR` and checks
/// every decoded value and rejection.
#[test]
#[ignore = "runs with a live PostgreSQL server via CRIBBLE_PG_COPY_DIR"]
fn pg_copy_read() {
  let dir = copy_dir();
  let expected = fixture_rows();
  let out_bytes = fs::read(dir.join("out.bin")).unwrap();
  let got_rows = parse_copy_binary(&out_bytes);
  assert_eq!(got_rows.len(), expected.len());

  let assert_float_eq = |got: Option<f64>, want: Option<f64>| match (got, want) {
    (None, None) => {}
    (Some(a), Some(b)) if b.is_nan() => assert!(a.is_nan(), "expected NaN, got {a}"),
    (Some(a), Some(b)) => assert_eq!(a.to_bits(), b.to_bits()),
    _ => panic!("float mismatch: {got:?} vs {want:?}"),
  };

  for (row_idx, (got, want)) in got_rows.iter().zip(expected.iter()).enumerate() {
    assert_eq!(got.len(), 17, "row {row_idx}");
    assert_eq!(read_int8(got[0].unwrap()), Ok(want.id));
    assert_eq!(got[1].map(|b| read_bool(b).unwrap()), want.c_bool);
    assert_eq!(
      got[2].map(|b| read_bytea(b).to_vec()),
      want.c_bytea,
      "row {row_idx} bytea"
    );
    assert_eq!(got[3].map(|b| read_int8(b).unwrap()), want.c_int8);
    assert_eq!(got[4].map(|b| read_text(b).unwrap()), want.c_text);
    assert_float_eq(got[5].map(|b| read_float8(b).unwrap()), want.c_float8);
    assert_eq!(
      got[6].map(|b| read_timestamptz(b).unwrap()),
      want.c_timestamptz,
      "row {row_idx} timestamptz"
    );
    match (got[7], want.c_numeric.as_deref()) {
      (None, None) => {}
      (Some(bytes), Some(text)) => {
        let mut scratch = Scratch::new_in(Global);
        let parsed = NumberBuf::parse(text, u32::MAX).unwrap();
        let read = read_numeric(bytes, 10_000, &mut scratch).unwrap();
        assert_eq!(read, parsed.as_number(), "row {row_idx} numeric");
        assert_eq!(
          read.scale(),
          parsed.as_number().scale(),
          "row {row_idx} numeric scale"
        );
      }
      _ => panic!("row {row_idx} numeric presence mismatch"),
    }
    assert_eq!(got[8].map(|b| read_uuid(b).unwrap()), want.c_uuid);

    // Arrays
    assert_eq!(
      got[9].map(|b| {
        read_array(b, Type::Bool)
          .unwrap()
          .map(|e| e.map(|v| read_bool(v).unwrap()))
          .collect::<Vec<_>>()
      }),
      want.a_bool
    );
    assert_eq!(
      got[10].map(|b| {
        read_array(b, Type::Bytea)
          .unwrap()
          .map(|e| e.map(|v| read_bytea(v).to_vec()))
          .collect::<Vec<_>>()
      }),
      want.a_bytea
    );
    assert_eq!(
      got[11].map(|b| {
        read_array(b, Type::Int8)
          .unwrap()
          .map(|e| e.map(|v| read_int8(v).unwrap()))
          .collect::<Vec<_>>()
      }),
      want.a_int8
    );
    assert_eq!(
      got[12].map(|b| {
        read_array(b, Type::Text)
          .unwrap()
          .map(|e| e.map(|v| read_text(v).unwrap()))
          .collect::<Vec<_>>()
      }),
      want.a_text
    );
    match (got[13], want.a_float8.as_deref()) {
      (None, None) => {}
      (Some(bytes), Some(expected_items)) => {
        let items: Vec<Option<f64>> = read_array(bytes, Type::Float8)
          .unwrap()
          .map(|e| e.map(|v| read_float8(v).unwrap()))
          .collect();
        assert_eq!(items.len(), expected_items.len());
        for (a, b) in items.into_iter().zip(expected_items.iter().copied()) {
          assert_float_eq(a, b);
        }
      }
      _ => panic!("row {row_idx} float8[] presence mismatch"),
    }
    assert_eq!(
      got[14].map(|b| {
        read_array(b, Type::Timestamptz)
          .unwrap()
          .map(|e| e.map(|v| read_timestamptz(v).unwrap()))
          .collect::<Vec<_>>()
      }),
      want.a_timestamptz
    );
    match (got[15], want.a_numeric.as_deref()) {
      (None, None) => {}
      (Some(bytes), Some(expected_items)) => {
        let elems: Vec<Option<&[u8]>> = read_array(bytes, Type::Numeric).unwrap().collect();
        assert_eq!(elems.len(), expected_items.len());
        for (elem, want_item) in elems.into_iter().zip(expected_items.iter()) {
          match (elem, want_item.as_deref()) {
            (None, None) => {}
            (Some(item_bytes), Some(text)) => {
              let mut scratch = Scratch::new_in(Global);
              let parsed = NumberBuf::parse(text, u32::MAX).unwrap();
              let read = read_numeric(item_bytes, 10_000, &mut scratch).unwrap();
              assert_eq!(read, parsed.as_number());
              assert_eq!(read.scale(), parsed.as_number().scale());
            }
            _ => panic!("row {row_idx} numeric[] element presence mismatch"),
          }
        }
      }
      _ => panic!("row {row_idx} numeric[] presence mismatch"),
    }
    assert_eq!(
      got[16].map(|b| {
        read_array(b, Type::Uuid)
          .unwrap()
          .map(|e| e.map(|v| read_uuid(v).unwrap()))
          .collect::<Vec<_>>()
      }),
      want.a_uuid
    );
  }

  // Verify special values emitted by PostgreSQL itself.
  let special_bytes = fs::read(dir.join("special.bin")).unwrap();
  let special_rows = parse_copy_binary(&special_bytes);
  assert_eq!(special_rows.len(), 1);
  let row = &special_rows[0];
  assert_eq!(row.len(), 8);

  let mut scratch = Scratch::new_in(Global);
  assert_eq!(
    read_numeric(row[0].unwrap(), 100, &mut scratch),
    Err(ReadError::NotFinite)
  );
  assert_eq!(
    read_numeric(row[1].unwrap(), 100, &mut scratch),
    Err(ReadError::NotFinite)
  );
  assert_eq!(
    read_numeric(row[2].unwrap(), 100, &mut scratch),
    Err(ReadError::NotFinite)
  );
  assert_eq!(read_timestamptz(row[3].unwrap()), Err(ReadError::NotFinite));
  assert_eq!(read_timestamptz(row[4].unwrap()), Err(ReadError::NotFinite));
  assert_eq!(read_timestamptz(row[5].unwrap()), Err(ReadError::Range));

  let lbound_items: Vec<Option<i64>> = read_array(row[6].unwrap(), Type::Int8)
    .unwrap()
    .map(|e| e.map(|v| read_int8(v).unwrap()))
    .collect();
  assert_eq!(lbound_items, [Some(10), Some(20), Some(30)]);
  assert_eq!(
    read_array(row[7].unwrap(), Type::Int8).unwrap_err(),
    ReadError::Dimensions
  );
}
