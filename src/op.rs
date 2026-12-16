// opcodes of the machine (docs/design.md, 5). shared by the loader, the machine and the assembler.

pub const MOVE: u8 = 0;
pub const LOADK: u8 = 1;
pub const LOADI: u8 = 2;
pub const LOADNIL: u8 = 3;
pub const LOADBOOL: u8 = 4;
pub const GETSLOT: u8 = 5;
pub const SETSLOT: u8 = 6;
pub const GETFUNC: u8 = 7;
pub const GETNAT: u8 = 8;
pub const NEWTABLE: u8 = 9;
pub const GETTABLE: u8 = 10;
pub const SETTABLE: u8 = 11;
pub const GETFIELD: u8 = 12;
pub const SETFIELD: u8 = 13;
pub const SETLIST: u8 = 14;
pub const SELF: u8 = 15;
pub const ADD: u8 = 16;
pub const SUB: u8 = 17;
pub const MUL: u8 = 18;
pub const DIV: u8 = 19;
pub const MOD: u8 = 20;
pub const POW: u8 = 21;
pub const IDIV: u8 = 22;
pub const BAND: u8 = 23;
pub const BOR: u8 = 24;
pub const BXOR: u8 = 25;
pub const SHL: u8 = 26;
pub const SHR: u8 = 27;
pub const UNM: u8 = 28;
pub const BNOT: u8 = 29;
pub const NOT: u8 = 30;
pub const LEN: u8 = 31;
pub const CONCAT: u8 = 32;
pub const JMP: u8 = 33;
pub const EQ: u8 = 34;
pub const LT: u8 = 35;
pub const LE: u8 = 36;
pub const TEST: u8 = 37;
pub const TESTSET: u8 = 38;
pub const CALL: u8 = 39;
pub const RETURN: u8 = 40;
pub const FORPREP: u8 = 41;
pub const FORLOOP: u8 = 42;
pub const IPAIRS: u8 = 43;
pub const PAIRS: u8 = 44;
pub const GETGLOBAL: u8 = 45;
pub const SETGLOBAL: u8 = 46;
/// number of opcodes
pub const COUNT: u8 = 47;

/// mnemonics, indexed by opcode (only for tools and tests)
#[cfg(feature = "std")]
pub const NAMES: [&str; COUNT as usize] = [
    "MOVE", "LOADK", "LOADI", "LOADNIL", "LOADBOOL", "GETSLOT", "SETSLOT", "GETFUNC", "GETNAT",
    "NEWTABLE", "GETTABLE", "SETTABLE", "GETFIELD", "SETFIELD", "SETLIST", "SELF", "ADD", "SUB",
    "MUL", "DIV", "MOD", "POW", "IDIV", "BAND", "BOR", "BXOR", "SHL", "SHR", "UNM", "BNOT", "NOT",
    "LEN", "CONCAT", "JMP", "EQ", "LT", "LE", "TEST", "TESTSET", "CALL", "RETURN", "FORPREP",
    "FORLOOP", "IPAIRS", "PAIRS", "GETGLOBAL", "SETGLOBAL",
];

/// the fields of an instruction word
#[inline]
pub fn opc(w: u32) -> u8 {
    w as u8
}
#[inline]
pub fn fa(w: u32) -> usize {
    ((w >> 8) & 0xff) as usize
}
#[inline]
pub fn fb(w: u32) -> usize {
    ((w >> 16) & 0xff) as usize
}
#[inline]
pub fn fc(w: u32) -> usize {
    (w >> 24) as usize
}
#[inline]
pub fn fbx(w: u32) -> usize {
    (w >> 16) as usize
}
#[inline]
pub fn fsbx(w: u32) -> i32 {
    ((w >> 16) as u16 as i16) as i32
}
