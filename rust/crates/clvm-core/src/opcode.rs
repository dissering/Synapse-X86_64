//! Bytecode instruction set, mirroring `clvm::Op` and `clvm::Instruction`.

/// Register bytecode opcodes, in the exact C++ order (the numeric values are
/// part of the serialized wire format).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Op {
    /// No operation.
    #[default]
    Nop = 0,
    /// R[A] .. R[A+B] = nil
    LoadNil,
    /// R[A] = (B != 0); if (C) pc++
    LoadBool,
    /// R[A] = K[B]
    LoadK,
    /// R[A] = (double)B
    LoadInt,
    /// R[A] = R[B]
    Move,
    /// R[A] = Upval[B]
    GetUpval,
    /// Upval[B] = R[A]
    SetUpval,
    /// close upvalues >= R[A]
    CloseUpvals,
    /// R[A] = Env[K[B]]
    GetGlobal,
    /// Env[K[B]] = R[A]
    SetGlobal,
    /// R[A] = new table(arr=B, hash=C)
    NewTable,
    /// R[A] = new table(), for template
    DupTable,
    /// R[A] = R[B][R[C]]
    GetTable,
    /// R[A][R[B]] = R[C]
    SetTable,
    /// R[A] = R[B][K[C]]
    GetField,
    /// R[A][K[B]] = R[C]
    SetField,
    /// R[A] = R[B][C]
    GetIndexInt,
    /// R[A][B] = R[C]
    SetIndexInt,
    /// R[A][C + i] = R[A + i] for i=1..B (B=0 => to top)
    SetList,
    /// R[A+1] = R[B]; R[A] = R[B][K[C]]
    Self_,
    /// R[A] = R[B] + R[C]
    Add,
    /// R[A] = R[B] - R[C]
    Sub,
    /// R[A] = R[B] * R[C]
    Mul,
    /// R[A] = R[B] / R[C]
    Div,
    /// R[A] = floor(R[B] / R[C])
    IDiv,
    /// R[A] = R[B] % R[C]
    Mod,
    /// R[A] = R[B] ^ R[C]
    Pow,
    /// R[A] = -R[B]
    Unm,
    /// R[A] = not R[B]
    Not,
    /// R[A] = #R[B]
    Len,
    /// R[A] = R[B] .. R[B+1] .. ... .. R[C]
    Concat,
    /// R[A] = (R[B] == R[C])
    Eq,
    /// R[A] = (R[B] != R[C])
    Neq,
    /// R[A] = (R[B] <  R[C])
    Lt,
    /// R[A] = (R[B] <= R[C])
    Le,
    /// R[A] = (R[B] >  R[C])
    Gt,
    /// R[A] = (R[B] >= R[C])
    Ge,
    /// pc += B (signed offset)
    Jmp,
    /// if not R[A] then pc += B
    JmpFalse,
    /// if R[A] then pc += B
    JmpTrue,
    /// if R[A] == nil then pc += B
    JmpNil,
    /// if not R[B] then R[A] = R[B]; pc += C else R[A] = R[B]
    AndTest,
    /// if R[B] then R[A] = R[B]; pc += C
    OrTest,
    /// R[A]..R[A+C-2] = R[A](R[A+1]..R[A+B-1]); B=0: vararg top; C=0: multret
    Call,
    /// return R[A](R[A+1]..R[A+B-1])
    TailCall,
    /// return R[A]..R[A+B-2]; B=0: to top; B=1: 0 results
    Return,
    /// R[A]..R[A+B-2] = ... ; B=0: multret to top
    Vararg,
    /// R[A] = closure(Proto[B])
    Closure,
    /// R[A]..R[A+2] numeric for prep; jump B
    ForPrep,
    /// numeric for step; jump B
    ForLoop,
    /// generic for call at R[A], C results into R[A+3..A+2+C]
    TForCall,
    /// if R[A+3] ~= nil then R[A+2] = R[A+3]; pc += B
    TForLoop,
}

impl Op {
    /// Every opcode in wire order.
    pub const ALL: [Op; 53] = [
        Op::Nop,
        Op::LoadNil,
        Op::LoadBool,
        Op::LoadK,
        Op::LoadInt,
        Op::Move,
        Op::GetUpval,
        Op::SetUpval,
        Op::CloseUpvals,
        Op::GetGlobal,
        Op::SetGlobal,
        Op::NewTable,
        Op::DupTable,
        Op::GetTable,
        Op::SetTable,
        Op::GetField,
        Op::SetField,
        Op::GetIndexInt,
        Op::SetIndexInt,
        Op::SetList,
        Op::Self_,
        Op::Add,
        Op::Sub,
        Op::Mul,
        Op::Div,
        Op::IDiv,
        Op::Mod,
        Op::Pow,
        Op::Unm,
        Op::Not,
        Op::Len,
        Op::Concat,
        Op::Eq,
        Op::Neq,
        Op::Lt,
        Op::Le,
        Op::Gt,
        Op::Ge,
        Op::Jmp,
        Op::JmpFalse,
        Op::JmpTrue,
        Op::JmpNil,
        Op::AndTest,
        Op::OrTest,
        Op::Call,
        Op::TailCall,
        Op::Return,
        Op::Vararg,
        Op::Closure,
        Op::ForPrep,
        Op::ForLoop,
        Op::TForCall,
        Op::TForLoop,
    ];

    /// Decode a wire byte, failing closed on unknown opcodes.
    pub fn from_u8(byte: u8) -> Option<Op> {
        Op::ALL.get(byte as usize).copied()
    }

    /// Wire byte.
    pub fn to_u8(self) -> u8 {
        self as u8
    }
}

/// Human-readable opcode name, matching the C++ `opcodeName`.
pub fn opcode_name(op: Op) -> &'static str {
    match op {
        Op::Nop => "NOP",
        Op::LoadNil => "LOADNIL",
        Op::LoadBool => "LOADBOOL",
        Op::LoadK => "LOADK",
        Op::LoadInt => "LOADINT",
        Op::Move => "MOVE",
        Op::GetUpval => "GETUPVAL",
        Op::SetUpval => "SETUPVAL",
        Op::CloseUpvals => "CLOSEUPVALS",
        Op::GetGlobal => "GETGLOBAL",
        Op::SetGlobal => "SETGLOBAL",
        Op::NewTable => "NEWTABLE",
        Op::DupTable => "DUPTABLE",
        Op::GetTable => "GETTABLE",
        Op::SetTable => "SETTABLE",
        Op::GetField => "GETFIELD",
        Op::SetField => "SETFIELD",
        Op::GetIndexInt => "GETINDEXINT",
        Op::SetIndexInt => "SETINDEXINT",
        Op::SetList => "SETLIST",
        Op::Self_ => "SELF",
        Op::Add => "ADD",
        Op::Sub => "SUB",
        Op::Mul => "MUL",
        Op::Div => "DIV",
        Op::IDiv => "IDIV",
        Op::Mod => "MOD",
        Op::Pow => "POW",
        Op::Unm => "UNM",
        Op::Not => "NOT",
        Op::Len => "LEN",
        Op::Concat => "CONCAT",
        Op::Eq => "EQ",
        Op::Neq => "NEQ",
        Op::Lt => "LT",
        Op::Le => "LE",
        Op::Gt => "GT",
        Op::Ge => "GE",
        Op::Jmp => "JMP",
        Op::JmpFalse => "JMPFALSE",
        Op::JmpTrue => "JMPTRUE",
        Op::JmpNil => "JMPNIL",
        Op::AndTest => "ANDTEST",
        Op::OrTest => "ORTEST",
        Op::Call => "CALL",
        Op::TailCall => "TAILCALL",
        Op::Return => "RETURN",
        Op::Vararg => "VARARG",
        Op::Closure => "CLOSURE",
        Op::ForPrep => "FORPREP",
        Op::ForLoop => "FORLOOP",
        Op::TForCall => "TFORCALL",
        Op::TForLoop => "TFORLOOP",
    }
}

/// One decoded instruction, mirroring `clvm::Instruction`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Instruction {
    /// Opcode.
    pub op: Op,
    /// First operand.
    pub a: i32,
    /// Second operand.
    pub b: i32,
    /// Third operand.
    pub c: i32,
    /// Source line.
    pub line: i32,
}

impl Instruction {
    /// Build an instruction.
    pub fn new(op: Op, a: i32, b: i32, c: i32, line: i32) -> Self {
        Self { op, a, b, c, line }
    }
}
