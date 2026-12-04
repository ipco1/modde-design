//! A reader for kiwi, the binary format inside Figma's `.fig` files (evanw/kiwi). A file carries its own schema
//! (the types of everything in it), so a message is decoded generically into [`Value`]s by that schema.
//!
//! ```text
//! binary schema:  varuint definition count, then per definition:
//!                   string name, byte kind (0 enum, 1 struct, 2 message), varuint field count, then per field:
//!                   string name, varint type, byte is_array, varuint value (a message's field id, an enum's value)
//!                 type < 0 is a native type (~type: bool, byte, int, uint, float, string, int64, uint64),
//!                 type >= 0 is the index of another definition
//! message:        a struct is its fields in order; a message is (varuint field id, value) pairs ended by id 0;
//!                 an array is a varuint count and its elements; an enum is a varuint
//! numbers:        varuint is 7 bits per byte, low first; varint is zigzag over that; a float is one 0 byte for zero,
//!                 else 4 little-endian bytes rotated left by 23 bits
//! ```
//!
//! The data is hostile: every read is bounds-checked, definitions, fields, depth and the number of values are capped,
//! array counts are checked against the bytes left, and nothing here panics.

use std::collections::BTreeMap;

/// Most definitions and fields per definition a schema may have.
const MAX_DEFINITIONS: usize = 4_000;
const MAX_FIELDS: usize = 4_000;
/// Deepest nesting of messages and structs.
const MAX_DEPTH: usize = 48;
/// Most values one message may hold (every number, string and array element counts).
const MAX_VALUES: usize = 40_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Enum,
    Struct,
    Message,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FieldType {
    Bool,
    Byte,
    Int,
    Uint,
    Float,
    Text,
    Int64,
    Uint64,
    /// The index of another definition.
    Defined(usize),
}

#[derive(Debug)]
struct Field {
    name: String,
    field_type: FieldType,
    is_array: bool,
    /// A message's field id, an enum's value.
    value: u32,
}

#[derive(Debug)]
struct Definition {
    name: String,
    kind: Kind,
    fields: Vec<Field>,
}

/// The types of a file's messages.
#[derive(Debug)]
pub(super) struct Schema {
    definitions: Vec<Definition>,
}

/// A decoded value.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Value {
    Bool(bool),
    Int(i64),
    Uint(u64),
    Float(f32),
    Text(String),
    /// A `byte[]`.
    Bytes(Vec<u8>),
    /// An enum value by its name (`#7` for a value the schema doesn't name).
    Enum(String),
    Array(Vec<Value>),
    /// A struct or a message: its fields by name. A message leaves out the fields it didn't send.
    Object(BTreeMap<String, Value>),
}

impl Value {
    pub(super) fn get(&self, name: &str) -> Option<&Value> {
        match self {
            Value::Object(fields) => fields.get(name),
            _ => None,
        }
    }

    pub(super) fn as_f32(&self) -> Option<f32> {
        match self {
            Value::Float(number) => Some(*number),
            Value::Int(number) => Some(*number as f32),
            Value::Uint(number) => Some(*number as f32),
            _ => None,
        }
    }

    pub(super) fn as_u64(&self) -> Option<u64> {
        match self {
            Value::Uint(number) => Some(*number),
            Value::Int(number) => u64::try_from(*number).ok(),
            _ => None,
        }
    }

    pub(super) fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(flag) => Some(*flag),
            _ => None,
        }
    }

    /// A string, or the name of an enum value.
    pub(super) fn as_str(&self) -> Option<&str> {
        match self {
            Value::Text(text) | Value::Enum(text) => Some(text),
            _ => None,
        }
    }

    pub(super) fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Value::Bytes(bytes) => Some(bytes),
            _ => None,
        }
    }

    /// The elements of an array, or none for anything else.
    pub(super) fn as_array(&self) -> &[Value] {
        match self {
            Value::Array(items) => items,
            _ => &[],
        }
    }
}

/// A byte cursor whose every read can fail.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Reader<'a> {
        Reader { bytes, at: 0 }
    }

    fn left(&self) -> usize {
        self.bytes.len() - self.at
    }

    fn byte(&mut self) -> Result<u8, String> {
        let byte = *self.bytes.get(self.at).ok_or("the data ends too soon")?;
        self.at += 1;
        Ok(byte)
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        if count > self.left() {
            return Err("the data ends too soon".into());
        }
        let bytes: &'a [u8] = self.bytes;
        let slice = &bytes[self.at..self.at + count];
        self.at += count;
        Ok(slice)
    }

    fn var_uint(&mut self) -> Result<u64, String> {
        let mut result = 0u64;
        let mut shift = 0u32;
        loop {
            let byte = self.byte()?;
            if shift >= 64 {
                return Err("a number is longer than 64 bits".into());
            }
            result |= u64::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                return Ok(result);
            }
            shift += 7;
        }
    }

    /// A varuint that is a count or an index: it has to fit what the data can hold.
    fn var_count(&mut self) -> Result<usize, String> {
        let value = self.var_uint()?;
        usize::try_from(value).map_err(|_| "a count is too big".to_owned())
    }

    /// Zigzag: 0, -1, 1, -2, ... as 0, 1, 2, 3, ...
    fn var_int(&mut self) -> Result<i64, String> {
        let value = self.var_uint()? as u32;
        Ok(i64::from(((value >> 1) as i32) ^ -((value & 1) as i32)))
    }

    fn var_int64(&mut self) -> Result<i64, String> {
        let value = self.var_uint()?;
        Ok(((value >> 1) as i64) ^ -((value & 1) as i64))
    }

    fn var_float(&mut self) -> Result<f32, String> {
        let first = *self.bytes.get(self.at).ok_or("the data ends too soon")?;
        if first == 0 {
            self.at += 1;
            return Ok(0.0);
        }
        let chunk = self.take(4)?;
        let bits = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        // The writer rotated the exponent into the first byte; this puts it back.
        Ok(f32::from_bits(bits.rotate_left(23)))
    }

    /// A string ended by a zero byte. Bytes that aren't UTF-8 become U+FFFD.
    fn text(&mut self) -> Result<String, String> {
        let rest = &self.bytes[self.at..];
        let length = rest.iter().position(|byte| *byte == 0).ok_or("a string has no end")?;
        let text = String::from_utf8_lossy(&rest[..length]).into_owned();
        self.at += length + 1;
        Ok(text)
    }
}

impl Schema {
    /// Reads a binary schema.
    pub(super) fn decode(bytes: &[u8]) -> Result<Schema, String> {
        let mut reader = Reader::new(bytes);
        let count = reader.var_count()?;
        if count > MAX_DEFINITIONS {
            return Err(format!("the schema has more than {MAX_DEFINITIONS} types"));
        }
        let mut definitions = Vec::with_capacity(count.min(1_024));
        for _ in 0..count {
            let name = reader.text()?;
            let kind = match reader.byte()? {
                0 => Kind::Enum,
                1 => Kind::Struct,
                2 => Kind::Message,
                other => return Err(format!("{name} has the unknown kind {other}")),
            };
            let field_count = reader.var_count()?;
            if field_count > MAX_FIELDS {
                return Err(format!("{name} has more than {MAX_FIELDS} fields"));
            }
            let mut fields = Vec::with_capacity(field_count.min(256));
            for _ in 0..field_count {
                let field_name = reader.text()?;
                let type_code = reader.var_int()?;
                let is_array = reader.byte()? & 1 == 1;
                let value = u32::try_from(reader.var_uint()?).map_err(|_| "a field id is too big".to_owned())?;
                // An enum's fields have no type; the writer stores 0.
                let field_type = if kind == Kind::Enum { FieldType::Bool } else { field_type_of(type_code)? };
                fields.push(Field { name: field_name, field_type, is_array, value });
            }
            definitions.push(Definition { name, kind, fields });
        }
        let schema = Schema { definitions };
        schema.check_references()?;
        Ok(schema)
    }

    /// Every `Defined` type points at a definition, and a message's field ids are unique and not 0.
    fn check_references(&self) -> Result<(), String> {
        for definition in &self.definitions {
            let mut ids = std::collections::BTreeSet::new();
            for field in &definition.fields {
                if let FieldType::Defined(index) = field.field_type {
                    if index >= self.definitions.len() {
                        return Err(format!("{}.{} names a type that isn't there", definition.name, field.name));
                    }
                }
                if definition.kind == Kind::Message && (field.value == 0 || !ids.insert(field.value)) {
                    return Err(format!("{} has a field id that is 0 or used twice", definition.name));
                }
            }
        }
        Ok(())
    }

    /// Decodes `bytes` as the message type named `root` (Figma's is `Message`).
    pub(super) fn decode_message(&self, root: &str, bytes: &[u8]) -> Result<Value, String> {
        let index = self
            .definitions
            .iter()
            .position(|definition| definition.name == root)
            .ok_or_else(|| format!("the schema has no {root} type"))?;
        let mut decoder = Decoder { schema: self, reader: Reader::new(bytes), values_left: MAX_VALUES };
        decoder.definition(index, 0)
    }
}

/// A native type from the negative codes (`~code` indexes the list), or a definition from the others.
fn field_type_of(code: i64) -> Result<FieldType, String> {
    if code >= 0 {
        return Ok(FieldType::Defined(code as usize));
    }
    match !code {
        0 => Ok(FieldType::Bool),
        1 => Ok(FieldType::Byte),
        2 => Ok(FieldType::Int),
        3 => Ok(FieldType::Uint),
        4 => Ok(FieldType::Float),
        5 => Ok(FieldType::Text),
        6 => Ok(FieldType::Int64),
        7 => Ok(FieldType::Uint64),
        other => Err(format!("the schema has the unknown native type {other}")),
    }
}

struct Decoder<'a> {
    schema: &'a Schema,
    reader: Reader<'a>,
    values_left: usize,
}

impl Decoder<'_> {
    fn spend(&mut self, count: usize) -> Result<(), String> {
        self.values_left = self.values_left.checked_sub(count).ok_or("the message holds too many values")?;
        Ok(())
    }

    fn definition(&mut self, index: usize, depth: usize) -> Result<Value, String> {
        if depth > MAX_DEPTH {
            return Err("the message is nested too deeply".into());
        }
        self.spend(1)?;
        let schema = self.schema;
        let definition = &schema.definitions[index];
        match definition.kind {
            Kind::Enum => {
                let value = self.reader.var_uint()?;
                let named = definition.fields.iter().find(|field| u64::from(field.value) == value);
                Ok(Value::Enum(named.map_or_else(|| format!("#{value}"), |field| field.name.clone())))
            }
            Kind::Struct => {
                let mut fields = BTreeMap::new();
                for field in &definition.fields {
                    fields.insert(field.name.clone(), self.field(field, depth)?);
                }
                Ok(Value::Object(fields))
            }
            Kind::Message => {
                let mut fields = BTreeMap::new();
                loop {
                    let id = self.reader.var_uint()?;
                    if id == 0 {
                        return Ok(Value::Object(fields));
                    }
                    let field = definition
                        .fields
                        .iter()
                        .find(|field| u64::from(field.value) == id)
                        .ok_or_else(|| format!("{} has no field {id}", definition.name))?;
                    fields.insert(field.name.clone(), self.field(field, depth)?);
                }
            }
        }
    }

    fn field(&mut self, field: &Field, depth: usize) -> Result<Value, String> {
        if !field.is_array {
            return self.single(field.field_type, depth);
        }
        let count = self.reader.var_count()?;
        if field.field_type == FieldType::Byte {
            self.spend(1)?;
            return Ok(Value::Bytes(self.reader.take(count)?.to_vec()));
        }
        // Every element takes at least one byte, so a count past the bytes left is a lie.
        if count > self.reader.left() {
            return Err("an array is longer than the data".into());
        }
        let mut items = Vec::with_capacity(count.min(1_024));
        for _ in 0..count {
            items.push(self.single(field.field_type, depth)?);
        }
        Ok(Value::Array(items))
    }

    fn single(&mut self, field_type: FieldType, depth: usize) -> Result<Value, String> {
        if let FieldType::Defined(index) = field_type {
            return self.definition(index, depth + 1);
        }
        self.spend(1)?;
        Ok(match field_type {
            FieldType::Bool => Value::Bool(self.reader.byte()? != 0),
            FieldType::Byte => Value::Uint(u64::from(self.reader.byte()?)),
            FieldType::Int => Value::Int(self.reader.var_int()?),
            FieldType::Uint => Value::Uint(self.reader.var_uint()?),
            FieldType::Float => Value::Float(self.reader.var_float()?),
            FieldType::Text => Value::Text(self.reader.text()?),
            FieldType::Int64 => Value::Int(self.reader.var_int64()?),
            FieldType::Uint64 => Value::Uint(self.reader.var_uint()?),
            FieldType::Defined(_) => return Err("a type was not resolved".into()),
        })
    }
}
