// the value of the machine: 8 bytes, Copy. strings and tables are small ids, not pointers.

use crate::num;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Value {
    #[default]
    Nil,
    Bool(bool),
    Int(i32),
    Float(f32),
    /// string constant of the image (constant index)
    KStr(u16),
    /// string of the heap (handle)
    HStr(u16),
    Table(u16),
    Func(u16),
    /// builtin: below 0x8000 this crate, else 0x8000 | host id
    Builtin(u16),
    /// live table of the host: reads and writes of its fields call the host at once
    /// (docs/design.md, 12)
    Live(u16),
}

impl Value {
    pub fn truthy(self) -> bool {
        !matches!(self, Value::Nil | Value::Bool(false))
    }

    pub fn is_nil(self) -> bool {
        matches!(self, Value::Nil)
    }

    pub fn is_str(self) -> bool {
        matches!(self, Value::KStr(_) | Value::HStr(_))
    }

    /// the name `type` gives
    pub fn type_name(self) -> &'static str {
        match self {
            Value::Nil => "nil",
            Value::Bool(_) => "boolean",
            Value::Int(_) | Value::Float(_) => "number",
            Value::KStr(_) | Value::HStr(_) => "string",
            Value::Table(_) | Value::Live(_) => "table",
            Value::Func(_) | Value::Builtin(_) => "function",
        }
    }

    /// equality without looking at string bytes: strings are equal only when they are the same
    /// constant or the same heap string. the machine compares string contents itself.
    pub fn raw_eq(self, o: Value) -> bool {
        match (self, o) {
            (Value::Int(a), Value::Float(b)) | (Value::Float(b), Value::Int(a)) => num::eq_if(a, b),
            (a, b) => a == b,
        }
    }

    /// 8 bytes for the heap: tag, three zero bytes, 4 bytes payload
    pub fn encode(self) -> [u8; 8] {
        let (t, p): (u8, u32) = match self {
            Value::Nil => (0, 0),
            Value::Bool(b) => (1, b as u32),
            Value::Int(i) => (2, i as u32),
            Value::Float(f) => (3, f.to_bits()),
            Value::KStr(i) => (4, i as u32),
            Value::HStr(i) => (5, i as u32),
            Value::Table(i) => (6, i as u32),
            Value::Func(i) => (7, i as u32),
            Value::Builtin(i) => (8, i as u32),
            Value::Live(i) => (9, i as u32),
        };
        let q = p.to_le_bytes();
        [t, 0, 0, 0, q[0], q[1], q[2], q[3]]
    }

    /// the inverse of encode; an unknown tag gives nil
    pub fn decode(b: [u8; 8]) -> Value {
        let p = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
        let s = p as u16;
        match b[0] {
            1 => Value::Bool(p != 0),
            2 => Value::Int(p as i32),
            3 => Value::Float(f32::from_bits(p)),
            4 => Value::KStr(s),
            5 => Value::HStr(s),
            6 => Value::Table(s),
            7 => Value::Func(s),
            8 => Value::Builtin(s),
            9 => Value::Live(s),
            _ => Value::Nil,
        }
    }
}
