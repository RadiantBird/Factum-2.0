use std::collections::HashMap;
use std::fmt;
use std::io::{self, Write};
use std::f64;

// -----------------------------------------------------------------------------
// VMの完全な実行に必要な、仮定された定義
// -----------------------------------------------------------------------------

// Instruction enumの定義
pub mod compiler {
    #[derive(Debug, Clone)]
    pub enum Instruction {
        // 関数定義
        FuncStart(String, usize), FuncEnd, 
        // データ操作
        PushInt(i32), PushReal(f64), PushBool(bool), PushStr(String),
        LoadVar(String), StoreVar(String),
        // 算術演算
        Add, Sub, Mul, Div, Mod, Pow, NegMod, // NegMod: 負の剰余 (-%)
        // 比較演算
        Eq, Neq, Lt, Gt, Leq, Geq,
        // 論理演算
        And, Or, Not,
        // 制御フロー
        IfStart, IfElse, IfEnd,
        WhileStart, WhileEnd,
        ForInit, ForCond, ForStep, ForEnd,
        // 脱出命令
        Break, Smash, Through, // Through: スタックから脱出するループ数Nを取得
        // 関数/システム
        Call(String, usize), ReturnVal,
        Print, Input, // Input: プロンプトを表示し、文字列入力を待つ
    }
}
use crate::compiler::Instruction;

// -----------------------------------------------------------------------------
// Value型の定義と演算子の実装
// -----------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum Value {
    Int(i32),
    Real(f64),
    Bool(bool),
    String(String),
}

impl Value {
    // 算術演算子: 加算 (Int/Realの型昇格とStringの連結をサポート)
    pub fn add(&self, other: &Value) -> Value {
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => Value::Int(a + b),
            (Value::Int(a), Value::Real(b)) => Value::Real(*a as f64 + b),
            (Value::Real(a), Value::Int(b)) => Value::Real(a + *b as f64),
            (Value::Real(a), Value::Real(b)) => Value::Real(a + b),
            (Value::String(a), Value::String(b)) => Value::String(format!("{}{}", a, b)), 
            _ => panic!("Addition not supported for types: {:?} + {:?}", self, other),
        }
    }

    // 算術演算子: 減算
    pub fn sub(&self, other: &Value) -> Value {
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => Value::Int(a - b),
            (Value::Int(a), Value::Real(b)) => Value::Real(*a as f64 - b),
            (Value::Real(a), Value::Int(b)) => Value::Real(a - *b as f64),
            (Value::Real(a), Value::Real(b)) => Value::Real(a - b),
            _ => panic!("Subtraction not supported for these types"),
        }
    }

    // 算術演算子: 乗算
    pub fn mul(&self, other: &Value) -> Value {
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => Value::Int(a * b),
            (Value::Int(a), Value::Real(b)) => Value::Real(*a as f64 * b),
            (Value::Real(a), Value::Int(b)) => Value::Real(a * *b as f64),
            (Value::Real(a), Value::Real(b)) => Value::Real(a * b),
            _ => panic!("Multiplication not supported for these types"),
        }
    }

    // 算術演算子: 除算 (仕様: 整数/整数の結果が小数になる場合はRealに変換)
    pub fn div(&self, other: &Value) -> Value {
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => {
                if *b == 0 { panic!("Division by zero"); }
                
                // 厳密な整数除算の結果判定と型昇格
                if *a % *b == 0 {
                    Value::Int(a / b) 
                } else {
                    Value::Real(*a as f64 / *b as f64) 
                }
            }
            (Value::Int(a), Value::Real(b)) => {
                if *b == 0.0 { panic!("Division by zero"); }
                Value::Real(*a as f64 / b)
            }
            (Value::Real(a), Value::Int(b)) => {
                if *b == 0 { panic!("Division by zero"); }
                Value::Real(a / *b as f64)
            }
            (Value::Real(a), Value::Real(b)) => {
                if *b == 0.0 { panic!("Division by zero"); }
                Value::Real(a / b)
            }
            _ => panic!("Division not supported for these types"),
        }
    }

    // 算術演算子: 剰余 (%) (仕様: 常に正の解/数学的剰余)
    pub fn modulo(&self, other: &Value) -> Value {
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => {
                if *b == 0 { panic!("Modulo by zero"); }
                // 正の剰余 (数学的剰余): (a % b + b) % b
                let result = (*a % *b + *b) % *b;
                Value::Int(result)
            }
            (Value::Int(a), Value::Real(b)) => {
                if *b == 0.0 { panic!("Modulo by zero"); }
                Value::Real((*a as f64).rem_euclid(*b)) 
            }
            (Value::Real(a), Value::Int(b)) => {
                if *b == 0 { panic!("Modulo by zero"); }
                Value::Real(a.rem_euclid(*b as f64))
            }
            (Value::Real(a), Value::Real(b)) => {
                if *b == 0.0 { panic!("Modulo by zero"); }
                Value::Real(a.rem_euclid(*b))
            }
            _ => panic!("Modulo not supported for these types"),
        }
    }

    // 算術演算子: 負の剰余 (-%) (仕様: Rustのデフォルト動作/負の解を許可)
    pub fn neg_mod(&self, other: &Value) -> Value {
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => {
                if *b == 0 { panic!("Negative Modulo by zero"); }
                Value::Int(a % b) 
            }
            (Value::Int(a), Value::Real(b)) => {
                if *b == 0.0 { panic!("Negative Modulo by zero"); }
                Value::Real((*a as f64) % *b)
            }
            (Value::Real(a), Value::Int(b)) => {
                if *b == 0 { panic!("Negative Modulo by zero"); }
                Value::Real(a % (*b as f64))
            }
            (Value::Real(a), Value::Real(b)) => {
                if *b == 0.0 { panic!("Negative Modulo by zero"); }
                Value::Real(a % *b)
            }
            _ => panic!("Negative Modulo not supported for these types"),
        }
    }

    // 算術演算子: 冪乗
    pub fn pow(&self, other: &Value) -> Value {
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => Value::Real((*a as f64).powi(*b)), 
            (Value::Int(a), Value::Real(b)) => Value::Real((*a as f64).powf(*b)),
            (Value::Real(a), Value::Int(b)) => Value::Real(a.powi(*b)),
            (Value::Real(a), Value::Real(b)) => Value::Real(a.powf(*b)),
            _ => panic!("Power operation not supported for these types"),
        }
    }
}

// Displayトレイトの実装 (Print命令用)
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Int(n) => write!(f, "{}", n),
            Value::Real(r) => write!(f, "{}", r),
            Value::Bool(b) => write!(f, "{}", b),
            Value::String(s) => write!(f, "{}", s),
        }
    }
}

// -----------------------------------------------------------------------------
// VM構造体と実行ロジック
// -----------------------------------------------------------------------------

// 関数定義のメタデータ
#[derive(Debug, Clone)]
pub struct Function {
    pub start_ip: usize, // 関数本体の開始IP
    pub arg_names: Vec<String>, // 引数名
}

// スタックフレーム: 関数呼び出しごとの実行状態を保持
pub struct Frame {
    pub vars: HashMap<String, Value>, // ローカル変数および引数
    pub return_ip: usize, // 呼び出し元の命令アドレス
    pub _stack_base: usize, // データスタックのベース位置 (現在未使用)
}

pub struct VM {
    pub stack: Vec<Value>, // データスタック
    pub global_vars: HashMap<String, Value>, // グローバル変数
    pub call_stack: Vec<Frame>, // コールスタック
    pub loop_jump_stack: Vec<usize>, // ループ/条件分岐のIPを保持するスタック
    pub func_map: HashMap<String, Function>, // 関数名からメタデータへのマッピング
}

impl VM {
    pub fn new() -> Self {
        Self {
            stack: Vec::new(),
            global_vars: HashMap::new(),
            call_stack: Vec::new(),
            loop_jump_stack: Vec::new(),
            func_map: HashMap::new(),
        }
    }

    // コードを実行する前に、関数マップを構築する
    fn build_func_map(&mut self, code: &[Instruction]) {
        self.func_map.clear();
        let code_len = code.len();
        
        for (ip, instr) in code.iter().enumerate() {
            if let Instruction::FuncStart(name, _) = instr {
                let mut arg_names: Vec<String> = Vec::new();
                let mut current_ip = ip + 1;
                let mut store_count = 0;

                // FuncStartの直後にある引数用のStoreVar命令を解析し、引数名を収集
                while current_ip < code_len {
                    match &code[current_ip] {
                        Instruction::StoreVar(var_name) => {
                            arg_names.push(var_name.clone());
                            store_count += 1;
                            current_ip += 1;
                        }
                        // Func本体の命令に遭遇したら引数収集終了
                        _ => break, 
                    }
                }

                let func = Function {
                    // FuncStart + 引数StoreVar群をスキップしたIPが本体の開始
                    start_ip: ip + 1 + store_count, 
                    arg_names: arg_names,
                };
                
                self.func_map.insert(name.clone(), func);
            }
        }
    }

    pub fn run(&mut self, code: &[Instruction]) {
        self.build_func_map(code);

        let code_len = code.len();
        let mut ip = 0;
        
        // --- 実行開始時の初期スキップ処理 (メインプログラムへジャンプ) ---
        while ip < code_len {
            match &code[ip] {
                // FuncStart命令に遭遇したら、オフセット分ジャンプして関数定義をスキップ
                Instruction::FuncStart(_, skip_offset) => {
                    ip += skip_offset; 
                    continue; // IPを更新したので、次のip += 1をスキップ
                }
                // FuncEndも初期スキップで処理されるため、ここでは何もしない
                Instruction::FuncEnd => {} 
                _ => break, // 関数定義以外の命令に遭遇したら、そこがメインプログラムの開始位置
            }
            ip += 1;
        }
        // ここで ip はメインプログラムの開始位置を指す

        // --- メイン実行ループ ---
        while ip < code_len {
            let instr = &code[ip];
            
            match instr {
                // FuncStart, FuncEnd, Call, ReturnVal, 脱出命令など、
                // IPをジャンプさせる命令は、命令の処理後に ip += 1 をスキップするために continue を使用します。
                Instruction::FuncStart(_, _) => {
                    // FuncStartに到達するのは、関数定義の初期スキップに失敗した場合のみ。通常は到達しない。
                    // VMの動作ロジックを信頼し、ここでは何もしないまま次の命令へ進む
                }
                // --- 関数定義の終端処理 ---
                Instruction::FuncEnd => {
                    // 関数本体の実行が自然にFuncEndに到達した場合
                    if let Some(frame) = self.call_stack.pop() {
                        ip = frame.return_ip;
                        // 戻り値がない場合（void関数）、スタック操作は行わない
                        continue;
                    } else {
                        // グローバルスコープでFuncEndに到達したら、プログラムを終了させる 
                        ip = code_len;
                        continue;
                    }
                }
                
                // --- データプッシュ ---
                Instruction::PushInt(n) => self.stack.push(Value::Int(*n)),
                Instruction::PushReal(r) => self.stack.push(Value::Real(*r)),
                Instruction::PushBool(b) => self.stack.push(Value::Bool(*b)),
                Instruction::PushStr(s) => self.stack.push(Value::String(s.clone())),
                
                // --- 変数のロード/ストア ---
                Instruction::LoadVar(name) => {
                    // ローカルスコープ優先 -> グローバルスコープ
                    let val = if let Some(frame) = self.call_stack.last() {
                        frame.vars.get(name)
                    } else {
                        self.global_vars.get(name)
                    };

                    match val {
                        Some(v) => self.stack.push(v.clone()),
                        None => panic!("Undefined variable: {}", name),
                    }
                }
                Instruction::StoreVar(name) => {
                    let val = self.stack.pop().expect("Stack underflow for StoreVar");
                    
                    // ローカルスコープ優先 -> グローバルスコープ
                    if let Some(frame) = self.call_stack.last_mut() {
                        frame.vars.insert(name.clone(), val);
                    } else {
                        self.global_vars.insert(name.clone(), val);
                    }
                }
                
                // --- 算術演算 ---
                Instruction::Add => {
                    let rhs = self.stack.pop().expect("Stack underflow: Add RHS");
                    let lhs = self.stack.pop().expect("Stack underflow: Add LHS");
                    self.stack.push(lhs.add(&rhs));
                }
                Instruction::Sub => {
                    let rhs = self.stack.pop().expect("Stack underflow: Sub RHS");
                    let lhs = self.stack.pop().expect("Stack underflow: Sub LHS");
                    self.stack.push(lhs.sub(&rhs));
                }
                Instruction::Mul => {
                    let rhs = self.stack.pop().expect("Stack underflow: Mul RHS");
                    let lhs = self.stack.pop().expect("Stack underflow: Mul LHS");
                    self.stack.push(lhs.mul(&rhs));
                }
                Instruction::Div => {
                    let rhs = self.stack.pop().expect("Stack underflow: Div RHS");
                    let lhs = self.stack.pop().expect("Stack underflow: Div LHS");
                    self.stack.push(lhs.div(&rhs));
                }
                Instruction::Mod => {
                    let rhs = self.stack.pop().expect("Stack underflow: Mod RHS");
                    let lhs = self.stack.pop().expect("Stack underflow: Mod LHS");
                    self.stack.push(lhs.modulo(&rhs));
                }
                Instruction::NegMod => { 
                    let rhs = self.stack.pop().expect("Stack underflow: NegMod RHS");
                    let lhs = self.stack.pop().expect("Stack underflow: NegMod LHS");
                    self.stack.push(lhs.neg_mod(&rhs));
                }
                Instruction::Pow => {
                    let rhs = self.stack.pop().expect("Stack underflow: Pow RHS");
                    let lhs = self.stack.pop().expect("Stack underflow: Pow LHS");
                    self.stack.push(lhs.pow(&rhs));
                }
                
                // --- 比較演算/論理演算 ---
                Instruction::Eq | Instruction::Neq | Instruction::Lt | Instruction::Gt | 
                Instruction::Leq | Instruction::Geq | Instruction::And | Instruction::Or => {
                    let rhs = self.stack.pop().expect("Stack underflow");
                    let lhs = self.stack.pop().expect("Stack underflow");
                    
                    let result: Value = match instr {
                        // 比較演算 (型昇格を伴う)
                        Instruction::Lt => Value::Bool(match (&lhs, &rhs) {
                            (Value::Int(a), Value::Int(b)) => a < b,
                            (Value::Int(a), Value::Real(b)) => (*a as f64) < *b,
                            (Value::Real(a), Value::Int(b)) => *a < (*b as f64),
                            (Value::Real(a), Value::Real(b)) => a < b,
                            _ => panic!("Lt not supported for these types: {:?} < {:?}", lhs, rhs),
                        }),
                        Instruction::Gt => Value::Bool(match (&lhs, &rhs) {
                            (Value::Int(a), Value::Int(b)) => a > b,
                            (Value::Int(a), Value::Real(b)) => (*a as f64) > *b,
                            (Value::Real(a), Value::Int(b)) => *a > (*b as f64),
                            (Value::Real(a), Value::Real(b)) => a > b,
                            _ => panic!("Gt not supported for these types: {:?} > {:?}", lhs, rhs),
                        }),
                        Instruction::Leq => Value::Bool(match (&lhs, &rhs) {
                            (Value::Int(a), Value::Int(b)) => a <= b,
                            (Value::Int(a), Value::Real(b)) => (*a as f64) <= *b,
                            (Value::Real(a), Value::Int(b)) => *a <= (*b as f64),
                            (Value::Real(a), Value::Real(b)) => a <= b,
                            _ => panic!("Leq not supported for these types: {:?} <= {:?}", lhs, rhs),
                        }),
                        Instruction::Geq => Value::Bool(match (&lhs, &rhs) {
                            (Value::Int(a), Value::Int(b)) => a >= b,
                            (Value::Int(a), Value::Real(b)) => (*a as f64) >= *b,
                            (Value::Real(a), Value::Int(b)) => *a >= (*b as f64),
                            (Value::Real(a), Value::Real(b)) => a >= b,
                            _ => panic!("Geq not supported for these types: {:?} >= {:?}", lhs, rhs),
                        }),
                        // 厳密な型比較
                        Instruction::Eq => Value::Bool(match (&lhs, &rhs) {
                            (Value::Int(a), Value::Int(b)) => a == b,
                            (Value::Real(a), Value::Real(b)) => a == b,
                            (Value::Bool(a), Value::Bool(b)) => a == b,
                            (Value::String(a), Value::String(b)) => a == b,
                            _ => false, // 異なる型の場合は false
                        }),
                        Instruction::Neq => Value::Bool(match (&lhs, &rhs) {
                            (Value::Int(a), Value::Int(b)) => a != b,
                            (Value::Real(a), Value::Real(b)) => a != b,
                            (Value::Bool(a), Value::Bool(b)) => a != b,
                            (Value::String(a), Value::String(b)) => a != b,
                            _ => true, // 異なる型の場合は true
                        }),
                        // 論理演算
                        Instruction::And => match (lhs, rhs) {
                            (Value::Bool(a), Value::Bool(b)) => Value::Bool(a && b),
                            _ => panic!("And operator requires two booleans"),
                        },
                        Instruction::Or => match (lhs, rhs) { // Or のロジックを追加
                            (Value::Bool(a), Value::Bool(b)) => Value::Bool(a || b),
                            _ => panic!("Or operator requires two booleans"),
                        },
                        _ => unreachable!("Logic error: Instruction {:?} should have been handled.", instr),
                    };
                    self.stack.push(result);
                }
                Instruction::Not => {
                    let val = self.stack.pop().expect("Stack underflow: Not");
                    match val {
                        Value::Bool(b) => self.stack.push(Value::Bool(!b)),
                        _ => panic!("Not operator requires a boolean"),
                    }
                }
                
                // --- 入出力 ---
                Instruction::Print => {
                    let val = self.stack.pop().expect("Stack underflow for Print");
                    print!("{}", val);
                    let _ = io::stdout().flush();
                }
                Instruction::Input => { 
                    let prompt_val = self.stack.pop().expect("Input requires prompt value on the stack");
                    print!("{}", prompt_val);
                    let _ = io::stdout().flush();
                    
                    let mut input = String::new();
                    match io::stdin().read_line(&mut input) {
                        Ok(_) => {
                            let s = input.trim_end().to_string();
                            self.stack.push(Value::String(s));
                        }
                        Err(error) => panic!("Failed to read input: {}", error),
                    }
                }
                
                // --- 制御フロー (If/While/For) ---
                Instruction::IfStart => {
                    let condition = self.stack.pop().expect("Stack underflow: IfStart");
                    let cond_bool = match condition {
                        Value::Bool(b) => b,
                        _ => panic!("IfStart requires a boolean on the stack"),
                    };
                    if !cond_bool {
                        let mut depth = 1;
                        while depth > 0 {
                            ip += 1;
                            if ip >= code_len { panic!("IfStart without matching IfEnd or IfElse"); }
                            match &code[ip] {
                                Instruction::IfStart => depth += 1,
                                Instruction::IfEnd => depth -= 1,
                                Instruction::IfElse => {
                                    if depth == 1 { break; } 
                                }
                                _ => {}
                            }
                        }
                    }
                }
                Instruction::IfElse => {
                    let mut depth = 1;
                    while depth > 0 {
                        ip += 1;
                        if ip >= code_len { panic!("IfElse without matching IfEnd"); }
                        match &code[ip] {
                            Instruction::IfStart => depth += 1,
                            Instruction::IfEnd => depth -= 1,
                            _ => {}
                        }
                    }
                }
                Instruction::IfEnd => {}
                Instruction::WhileStart => {
                    self.loop_jump_stack.push(ip);
                }
                Instruction::WhileEnd => {
                    let condition = self.stack.pop().expect("Stack underflow: WhileEnd");
                    let cond_bool = match condition {
                        Value::Bool(b) => b,
                        _ => panic!("WhileEnd requires a boolean on the stack"),
                    };
                    
                    let loop_start_ip_index = self.loop_jump_stack.iter().rposition(|&p| 
                        matches!(code[p], Instruction::WhileStart)
                    );
                    
                    if cond_bool {
                        if let Some(loop_start) = loop_start_ip_index {
                            ip = self.loop_jump_stack[loop_start];
                            continue;
                        } else {
                            panic!("WhileEnd without matching WhileStart in loop_jump_stack");
                        }
                    } else {
                        if let Some(loop_start_index) = loop_start_ip_index {
                            self.loop_jump_stack.remove(loop_start_index);
                        } else {
                            panic!("WhileEnd without matching WhileStart in loop_jump_stack");
                        }
                    }
                }
                Instruction::ForInit => {}
                
                // ★修正点: ForCondのジャンプ処理を変更し、ForEndの次へジャンプすることでスタックアンダーフローを回避
                Instruction::ForCond => {
                    self.loop_jump_stack.push(ip); // ForCondのIPを格納 (ジャンプ先として利用)
                    
                    // 条件をチェック (ForCondはスタックから条件を消費する)
                    let condition = self.stack.pop().expect("Stack underflow: ForCond requires condition");
                    let cond_bool = match condition {
                        Value::Bool(b) => b,
                        _ => panic!("ForCond requires a boolean on the stack"),
                    };
                    
                    if !cond_bool {
                        // 条件がFALSE: ループ全体をスキップ (ForEndの次へジャンプ)
                        let mut depth = 1;
                        let mut ip_search = ip; 
                        
                        while depth > 0 {
                            ip_search += 1;
                            if ip_search >= code_len { panic!("ForCond without matching ForEnd"); }
                            match &code[ip_search] {
                                Instruction::ForCond => depth += 1,
                                Instruction::ForEnd => {
                                    if depth == 1 { 
                                        ip = ip_search + 1; // ForEndの次へジャンプ
                                        break; 
                                    } else {
                                        depth -= 1;
                                    }
                                }
                                _ => {}
                            }
                        }
                        
                        // IPマーカーをスタックから削除
                        let loop_start_ip_index = self.loop_jump_stack.iter().rposition(|&p| 
                            matches!(code[p], Instruction::ForCond)
                        ).expect("ForCond exit: No matching ForCond IP in stack");
                        self.loop_jump_stack.remove(loop_start_ip_index);
                        
                        continue; // IPは既に更新されているため、ip++をスキップ
                    }
                }
                Instruction::ForStep => {}
                
                // Instruction::ForEnd: ループ継続時の条件チェックとジャンプ
                Instruction::ForEnd => {
                    // ForStepの最後に計算された条件値 (i < max) をスタックから取得
                    let condition = self.stack.pop().expect("Stack underflow: Missing loop condition result before ForEnd. The condition check (Lt/Gt/etc.) must precede ForEnd.");
                    let cond_bool = match condition {
                        Value::Bool(b) => b,
                        _ => panic!("ForEnd requires a boolean on the stack"),
                    };

                    // ForCondのIPを取得
                    let loop_start_ip_index = self.loop_jump_stack.iter().rposition(|&p| 
                        matches!(code[p], Instruction::ForCond)
                    ).expect("ForEnd without matching ForCond in loop_jump_stack");
                    
                    // 条件に基づいてジャンプを決定
                    if cond_bool {
                        // 条件がTRUE: ループ継続。ForCondの次（ループ本体の先頭）にジャンプ
                        let for_cond_ip = self.loop_jump_stack[loop_start_ip_index];
                        ip = for_cond_ip + 1; // Start of loop body
                        continue;
                    } else {
                        // 条件がFALSE: ループ終了。
                        // ループマーカーをジャンプスタックから削除
                        self.loop_jump_stack.remove(loop_start_ip_index);
                        // ip += 1でForEndの次の命令へ進む (デフォルトの ip += 1 で処理)
                    }
                }
                
                // --- 脱出命令 ---
                // ★修正点: Breakのジャンプ処理を変更し、ForEndの次へジャンプすることでForEndの誤実行を回避
                Instruction::Break => {
                    // 最も内側のループIPをスタックから削除 
                    let loop_start_ip_index = self.loop_jump_stack.iter().rposition(|&p| 
                        matches!(code[p], Instruction::WhileStart) || matches!(code[p], Instruction::ForCond)
                    ).expect("Break called outside of a loop");
                    
                    self.loop_jump_stack.remove(loop_start_ip_index);

                    let mut depth = 0;
                    loop {
                        ip += 1;
                        if ip >= code_len { panic!("Break without matching end instruction"); }
                        
                        match &code[ip] {
                            Instruction::WhileStart | Instruction::ForCond => depth += 1,
                            Instruction::WhileEnd | Instruction::ForEnd => {
                                if depth == 0 { 
                                    ip += 1; // 終了命令の次へジャンプ
                                    break; 
                                } else { 
                                    depth -= 1; 
                                }
                            }
                            _ => {}
                        }
                    }
                    continue; // IPは更新されているため、ip++をスキップ
                }
                Instruction::Smash => {
                    // 全てのループIPをクリア
                    self.loop_jump_stack.clear(); 
                    
                    // 現在の関数の FuncEnd までジャンプ
                    let mut depth = 0;
                    loop {
                        ip += 1;
                        if ip >= code_len { break; } 
                        match &code[ip] {
                            Instruction::FuncEnd => {
                                if depth == 0 { break; } else { depth -= 1; }
                            }
                            Instruction::FuncStart(_, _) => depth += 1,
                            _ => {}
                        }
                    }
                    continue; 
                }
                Instruction::Through(_) => { 
                    // Nをスタックから取得
                    let num_loops_val = self.stack.pop().expect("Through requires N on the stack");
                    let num_loops = match num_loops_val {
                        Value::Int(n) if n >= 0 => n as usize,
                        _ => panic!("Through argument must be a non-negative integer"),
                    };

                    for _ in 0..num_loops {
                        // ループ開始IPをスタックから削除
                        let loop_start_ip_index = self.loop_jump_stack.iter().rposition(|&p| 
                            matches!(code[p], Instruction::WhileStart) || matches!(code[p], Instruction::ForCond)
                        ).expect("Through: Not enough active loops to exit");
                        
                        self.loop_jump_stack.remove(loop_start_ip_index);

                        // 対応するWhileEnd/ForEndの次までジャンプ
                        let mut depth = 0;
                        loop {
                            ip += 1;
                            if ip >= code_len { panic!("Through without matching end instruction"); }
                            
                            match &code[ip] {
                                Instruction::WhileStart | Instruction::ForCond => depth += 1,
                                Instruction::WhileEnd | Instruction::ForEnd => {
                                    if depth == 0 { 
                                        ip += 1; // 終了命令の次へジャンプ
                                        break; 
                                    } else { 
                                        depth -= 1; 
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    continue;
                }
                
                // --- 関数関連の命令 (中断部分の補完) ---
                Instruction::Call(name, num_args) => {
                    if let Some(func_meta) = self.func_map.get(name) {
                        
                        let return_ip = ip + 1;
                        
                        // 1. 引数をスタックからポップ (逆順になっているため、後で反転)
                        let mut args_values: Vec<Value> = Vec::new();
                        for _ in 0..*num_args {
                            args_values.push(self.stack.pop().expect("Stack underflow: missing function arguments"));
                        }
                        args_values.reverse(); // 正しい引数の順序に戻す
                        
                        // 2. 新しいスタックフレームを作成
                        let mut new_frame = Frame {
                            vars: HashMap::new(),
                            return_ip: return_ip,
                            _stack_base: self.stack.len(), // 現在のスタック長をベースとする
                        };

                        // 3. 引数をローカル変数としてフレームに格納
                        for (arg_name, arg_val) in func_meta.arg_names.iter().zip(args_values.into_iter()) {
                            new_frame.vars.insert(arg_name.clone(), arg_val);
                        }
                        
                        // 4. フレームをコールスタックにプッシュ
                        self.call_stack.push(new_frame);

                        // 5. IPを関数本体の開始位置へジャンプ
                        ip = func_meta.start_ip;
                        continue; // IPを更新したので、ip++をスキップ
                    } else {
                        panic!("Undefined function call: {}", name);
                    }
                }
                
                Instruction::ReturnVal => {
                    // 戻り値はスタックの一番上にあると仮定
                    let return_val = self.stack.pop().expect("Stack underflow: missing return value");
                    
                    // 1. フレームをポップし、戻りIPを取得
                    if let Some(frame) = self.call_stack.pop() {
                        ip = frame.return_ip;
                        
                        // 2. 戻り値をスタックにプッシュ
                        self.stack.push(return_val);
                        continue; // IPを更新したので、ip++をスキップ
                    } else {
                        // グローバルスコープでのReturnValはプログラム終了を意味する
                        ip = code_len;
                        continue;
                    }
                }
                
            }
            ip += 1;
        }
        
        // プログラム終了後のスタックの内容を表示 (デバッグ用)
        if !self.stack.is_empty() {
            println!("\n--- Program finished. Final stack state ---");
            for val in &self.stack {
                println!("{}", val);
            }
        }
    }
}
