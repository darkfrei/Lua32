// error codes (docs/design.md, 9): a short code and a one line hint for each.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    BadImage,
    BadCode,
    UnknownNative,
    Steps,
    Depth,
    Stack,
    HeapFull,
    BadRef,
    Arith,
    Compare,
    Concat,
    Index,
    Call,
    TableIndexNil,
    TableIndexNan,
    DivZero,
    ModZero,
    Bitwise,
    StrTooLong,
    Args,
    User,
    ForInit,
    ForLimit,
    ForStep,
    ForStepZero,
    ModuleMissing,
    ModuleCycle,
    ModuleLoad,
    ModuleLimit,
    PinMode,
    PinBusy,
    NoField,
    GfxFull,
}

impl Error {
    fn info(self) -> (&'static str, &'static str) {
        match self {
            Error::BadImage => ("bad_image", "the image is damaged or not a lua32 image"),
            Error::BadCode => ("bad_code", "an instruction of the image is not valid"),
            Error::UnknownNative => ("unknown_native", "the image imports a function nobody has"),
            Error::Steps => ("steps", "the program ran too long: raise the step limit"),
            Error::Depth => ("depth", "calls are nested too deep: raise the depth limit"),
            Error::Stack => ("stack", "the stack is too small for this call"),
            Error::HeapFull => ("heap_full", "out of heap memory after a collection"),
            Error::BadRef => ("bad_ref", "a heap reference is damaged (a bug)"),
            Error::Arith => ("arith", "arithmetic on a value that is not a number"),
            Error::Compare => ("compare", "only two numbers or two strings can be ordered"),
            Error::Concat => ("concat", "only strings and numbers can be joined with .."),
            Error::Index => ("index", "indexing something that is not a table"),
            Error::Call => ("call", "calling something that is not a function"),
            Error::TableIndexNil => ("table_index_nil", "a table key can not be nil"),
            Error::TableIndexNan => ("table_index_nan", "a table key can not be nan"),
            Error::DivZero => ("div_zero", "integer division by zero"),
            Error::ModZero => ("mod_zero", "integer modulo by zero"),
            Error::Bitwise => ("bitwise", "bitwise operation needs integers"),
            Error::StrTooLong => ("str_too_long", "the string is longer than the limit"),
            Error::Args => ("args", "a function got a wrong argument"),
            Error::User => ("user", "error() was called; see error_value"),
            Error::ForInit => ("for_init", "the initial value of a for loop must be a number"),
            Error::ForLimit => ("for_limit", "the limit of a for loop must be a number"),
            Error::ForStep => ("for_step", "the step of a for loop must be a number"),
            Error::ForStepZero => ("for_step_zero", "the step of a for loop is zero"),
            Error::ModuleMissing => ("module_missing", "require: no such module; error_value is its name"),
            Error::ModuleCycle => ("module_cycle", "require: the module is still loading (a cycle)"),
            Error::ModuleLoad => ("module_load", "require: the module could not be translated or loaded"),
            Error::ModuleLimit => ("module_limit", "require: too many modules, or no room for one"),
            Error::PinMode => ("pin_mode", "the pin is not in a mode that allows this"),
            Error::PinBusy => ("pin_busy", "the firmware uses this pin (display, card, keys, usb)"),
            Error::NoField => ("no_field", "no such field, or it can not be written"),
            Error::GfxFull => ("gfx_full", "the display list is full: draw less in one tick (gfx.cls starts it again)")
        }
    }

    /// the short code, for example "heap_full"
    pub fn code(self) -> &'static str {
        self.info().0
    }

    /// one line of advice
    pub fn hint(self) -> &'static str {
        self.info().1
    }
}

/// an error with the place where it happened
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Fault {
    pub code: Error,
    pub func: u16,
    pub pc: u16,
}
