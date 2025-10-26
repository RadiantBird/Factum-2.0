use std::fmt;
use crate::parser::{Expr, Stmt, BinOp, UnaryOp, AssignOp, TableEntry, AssignTarget}; 

// バイトコード命令
#[derive(Debug, Clone)]
pub enum Instruction {
    // 値の操作
    PushInt(i32),
    PushReal(f64),
    PushBool(bool),
    PushStr(String),
    PushMaybe, 
    
    // 変数の操作
    LoadVar(String),
    StoreVar(String),
    CastStore(String), // << (キャスト代入) 用に追加
    
    // 算術演算子
    Add, Sub, Mul, Div, Mod, Pow,
    NegMod, 
    
    // 比較・論理演算子
    Eq, Neq, Lt, Gt, Leq, Geq, And, Or, Not,
    
    // 入出力
    Print,
    Input, 

    // 制御フロー (If/Else)
    IfStart,
    IfElse,
    IfEnd,

    // 制御フロー (While)
    WhileStart,
    WhileEnd,

    // 制御フロー (Break/Smash/Through)
    Break,
    Smash,
    Through(()), // 引数 () を持つことが判明したため修正

    ForInit,
    ForCond, 
    ForStep, 
    ForEnd,

    // 関数関連
    FuncStart(String, usize), 
    FuncEnd,
    Call(String, usize), 
    ReturnVal, 

    // 構造体/テーブル関連
    NewTable,             // 新しい空のテーブルを作成しプッシュ
    StoreIndex,           // Table[Index] = Value (スタック: Value, Index, Table)
    LoadMember(String),   // obj.key 
    // [重要] テーブルメンバー再代入 t.a = 10 用の命令
    StoreMember(String), // 未使用のためコメントアウト
    LoadIndex,            // obj[key]
}
// `Display`トレイトの実装 (デバッグ出力用)
impl fmt::Display for Instruction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self)
    }
}


pub struct Compiler {
    pub code: Vec<Instruction>,
    // 警告を解消するため、フィールド名を _ でプレフィックス
    _loop_stack: Vec<usize>, 
    _if_stack: Vec<usize>,
}


impl Compiler {
    pub fn new() -> Self {
        Self { 
            code: Vec::new(),
            _loop_stack: Vec::new(), 
            _if_stack: Vec::new(),
        }
    }

    // 既存の compile_stmt の中で Stmt::Assign を1箇所に統合した例
    pub fn compile_stmt(&mut self, stmt: &Stmt) {
        match stmt {
            // Assign を一箇所で処理（重複パターンを削除）
            Stmt::Assign(target, op, expr) => {
                match target {
                    AssignTarget::Variable(name) => {
                        match op {
                            AssignOp::Eq => {
                                self.compile_expr(expr);
                                self.code.push(Instruction::StoreVar(name.clone()));
                            }
                            AssignOp::AddEq | AssignOp::SubEq | AssignOp::MulEq | AssignOp::DivEq => {
                                self.code.push(Instruction::LoadVar(name.clone()));
                                self.compile_expr(expr);
                                let arith = match op {
                                    AssignOp::AddEq => Instruction::Add,
                                    AssignOp::SubEq => Instruction::Sub,
                                    AssignOp::MulEq => Instruction::Mul,
                                    AssignOp::DivEq => Instruction::Div,
                                    _ => unreachable!(),
                                };
                                self.code.push(arith);
                                self.code.push(Instruction::StoreVar(name.clone()));
                            }
                            AssignOp::LShiftEq => {
                                self.compile_expr(expr);
                                self.code.push(Instruction::CastStore(name.clone()));
                            }
                        }
                    }

                    AssignTarget::MemberAccess(base_expr, member_name) => {
                        // t.a = expr  -> compile base (table), compile expr (value), StoreMember(member)
                        self.compile_expr(base_expr);
                        self.compile_expr(expr);
                        self.code.push(Instruction::StoreMember(member_name.clone()));
                    }

                    AssignTarget::IndexAccess(base_expr, index_expr) => {
                        // t[key] = expr -> compile base (table), index, value, then StoreIndex
                        self.compile_expr(base_expr);
                        self.compile_expr(index_expr);
                        self.compile_expr(expr);
                        self.code.push(Instruction::StoreIndex);
                    }
                }
            }

            // 以降、他の Stmt の処理は既存の実装をそのまま残してください
            Stmt::VarDecl(_var_type, name, expr, _is_struct) => {
                // ...existing VarDecl handling...
                self.compile_expr(expr);
                self.code.push(Instruction::StoreVar(name.clone()));
            }
            Stmt::ExprStmt(expr) => self.compile_expr(expr),
            Stmt::FuncDecl(name, args, body) => {
                // ...existing FuncDecl handling...
                let start_ip = self.code.len();
                self.code.push(Instruction::FuncStart(name.clone(), 0));
                for arg_name in args {
                    self.code.push(Instruction::StoreVar(arg_name.clone()));
                }
                for stmt in body {
                    self.compile_stmt(stmt);
                }
                self.code.push(Instruction::FuncEnd);
                let end_ip = self.code.len();
                let offset = end_ip - start_ip;
                if let Instruction::FuncStart(_, skip) = &mut self.code[start_ip] {
                    *skip = offset;
                }
            }
            Stmt::Return(expr) => {
                self.compile_expr(expr);
                self.code.push(Instruction::ReturnVal);
            }
            Stmt::If(cond, then_block, else_block) => {
                self.compile_expr(cond);
                self.code.push(Instruction::IfStart); 

                for stmt in then_block {
                    self.compile_stmt(stmt);
                }

                if !else_block.is_empty() {
                    self.code.push(Instruction::IfElse); 
                    for stmt in else_block {
                        self.compile_stmt(stmt);
                    }
                }
                self.code.push(Instruction::IfEnd);
            }
            Stmt::While(cond, body) => {
                self.code.push(Instruction::WhileStart); 
                
                // 最初の条件評価
                self.compile_expr(cond);
                
                for stmt in body {
                    self.compile_stmt(stmt);
                }
                
                // ループ継続のための条件評価
                self.compile_expr(cond); 
                self.code.push(Instruction::WhileEnd); 
            }
            
            // --- Forループ命令の修正 (Whileループへの脱糖: Desugaring to While Loop) ---
            Stmt::For(_var_type, var_name, start_expr, end_expr, step_expr_opt, body) => {
                
                let step_expr_compiled = if let Some(step_expr) = step_expr_opt.as_ref() {
                    step_expr
                } else {
                    &Expr::Int(1)
                };
                
                let comparison_instr = match step_expr_compiled {
                    Expr::Int(n) if *n < 0 => Instruction::Geq, 
                    _ => Instruction::Leq, 
                };
                
                // 1. 初期化: i = start_expr
                self.compile_expr(start_expr);
                self.code.push(Instruction::StoreVar(var_name.clone()));
                
                // 2. ループ開始: WhileStart
                self.code.push(Instruction::WhileStart); 
                
                // 条件評価のロジック
                let compile_condition = |compiler: &mut Self| {
                    compiler.code.push(Instruction::LoadVar(var_name.clone()));
                    compiler.compile_expr(end_expr);
                    compiler.code.push(comparison_instr.clone());
                };

                // 3. 最初の条件評価
                compile_condition(self);

                // 4. ループ本体
                for stmt in body {
                    self.compile_stmt(stmt);
                }
                
                // 5. ループ変数更新
                self.code.push(Instruction::LoadVar(var_name.clone()));
                self.compile_expr(step_expr_compiled);
                self.code.push(Instruction::Add);
                self.code.push(Instruction::StoreVar(var_name.clone()));
                
                // 6. ループ継続のための条件評価
                compile_condition(self);
                
                // 7. ループ終了判定: WhileEnd
                self.code.push(Instruction::WhileEnd);
            }
            
            Stmt::Break => {
                self.code.push(Instruction::Break);
            }
            Stmt::Smash => {
                self.code.push(Instruction::Smash);
            }
            Stmt::Through(_level) => {
                self.code.push(Instruction::Through(())); 
            }
        }
    }

    pub fn compile_expr(&mut self, expr: &Expr) {
        match expr {
            Expr::Int(n) => self.code.push(Instruction::PushInt(*n)),
            Expr::Real(r) => self.code.push(Instruction::PushReal(*r)),
            Expr::Bool(b) => self.code.push(Instruction::PushBool(*b)),
            Expr::Maybe => self.code.push(Instruction::PushMaybe), 
            Expr::Variable(name) => self.code.push(Instruction::LoadVar(name.clone())),

            Expr::UnaryOp(op, expr) => {
                match op {
                    UnaryOp::Neg => {
                        self.code.push(Instruction::PushInt(0));
                        self.compile_expr(expr);
                        self.code.push(Instruction::Sub);
                    }
                    UnaryOp::Not => {
                        self.compile_expr(expr);
                        self.code.push(Instruction::Not);
                    }
                }
            }

            Expr::BinaryOp(lhs, op, rhs) => {
                if let (BinOp::Eq, Expr::Bool(false)) = (op, &**rhs) { 
                    self.compile_expr(lhs);
                    self.code.push(Instruction::Not);
                    return;
                }
                
                self.compile_expr(lhs);
                self.compile_expr(rhs);
                let instr = match op {
                    BinOp::Add => Instruction::Add,
                    BinOp::Sub => Instruction::Sub,
                    BinOp::Mul => Instruction::Mul,
                    BinOp::Div => Instruction::Div,
                    BinOp::Mod => Instruction::Mod,
                    BinOp::Pow => Instruction::Pow,
                    BinOp::NegMod => Instruction::NegMod, 
                    BinOp::Eq => Instruction::Eq,
                    BinOp::Neq => Instruction::Neq,
                    BinOp::Lt => Instruction::Lt,
                    BinOp::Gt => Instruction::Gt,
                    BinOp::Leq => Instruction::Leq,
                    BinOp::Geq => Instruction::Geq,
                    BinOp::And => Instruction::And,
                    BinOp::Or => Instruction::Or,
                };
                self.code.push(instr);
            }
            Expr::Str(s) => self.code.push(Instruction::PushStr(s.clone())),
            
            Expr::FuncCall(name, args) => {
                // **[FIX]** 引数を逆順でスタックに積む
                // これにより、pop時に正しい順序で取り出される
                // 例: sqrt(2, 0.0001, 100) -> スタック: [100, 0.0001, 2]
                //     pop順: 2, 0.0001, 100 (正しい順序)
                for arg in args.iter().rev() {
                    self.compile_expr(arg);
                }
                
                let num_args = args.len();
                if name == "print" {
                    self.code.push(Instruction::Print);
                } else if name == "input" { 
                    self.code.push(Instruction::Input);
                } else {
                    self.code.push(Instruction::Call(name.clone(), num_args));
                }
            }
            
            Expr::MemberAccess(obj_expr, member_name) => {
                if let Expr::Int(0) = &**obj_expr {
                    if member_name == "0001" {
                        panic!("\n[FATAL ERROR]: The expression '0.0001' was incorrectly parsed as MemberAccess(0, \"0001\").\n       Please fix the parser to correctly interpret '0.0001' as Expr::Real(0.0001) instead of MemberAccess.\n");
                    }
                }
                
                self.compile_expr(obj_expr);
                self.code.push(Instruction::LoadMember(member_name.clone()));
            }
            
            Expr::Table(entries) => {
                // NewTableで空のテーブルTをスタックにプッシュ: [..., T]
                self.code.push(Instruction::NewTable);
                let mut array_index = 1;

                for entry in entries {
                    match entry {
                        TableEntry::ArrayValue(value_expr) => {
                            // 1. Index (1, 2, 3...) をプッシュ: [..., T, Index]
                            self.code.push(Instruction::PushInt(array_index));
                            // 2. Value ("apple"など) をプッシュ: [..., T, Index, Value]
                            self.compile_expr(value_expr); 
                            // 3. StoreIndex: Pop Value, Pop Index, Pop Table(T), Tを更新し、Tをスタックに戻す (VM側修正を前提)
                            self.code.push(Instruction::StoreIndex); 
                            
                            array_index += 1;
                        }
                        TableEntry::DictValue { key, value } => {
                            // 1. Key をプッシュ: [..., T, Key]
                            self.code.push(Instruction::PushStr(key.clone()));
                            // 2. Value をプッシュ: [..., T, Key, Value]
                            self.compile_expr(value); 
                            // 3. StoreIndex: Pop Value, Pop Key, Pop Table(T), Tを更新し、Tをスタックに戻す (VM側修正を前提)
                            self.code.push(Instruction::StoreIndex);
                        }
                    }
                }
                // Tableリテラル全体が評価された後、最終的なTがスタックに残っている
            }

            Expr::IndexAccess(obj_expr, index_expr) => {
                self.compile_expr(obj_expr);
                self.compile_expr(index_expr);
                self.code.push(Instruction::LoadIndex);
            }
        }
    }

    pub fn compile(&mut self, stmts: &[Stmt]) {
        for stmt in stmts {
            self.compile_stmt(stmt);
        }
    }
}