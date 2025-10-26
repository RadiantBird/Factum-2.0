use crate::vm_state::{VM, Function, Frame}; 
// 修正: Instructionの定義元である compiler モジュールからインポート
use crate::compiler::Instruction; 
use crate::value::Value; 
use std::collections::HashMap;
use std::io::{self, Write};
use std::f64;
use std::rc::Rc; 
use std::cell::RefCell; 

// 変数が存在するスコープを示すヘルパーEnum (変更なし)
enum VarScope<'a> {
    Local(&'a mut HashMap<String, Value>),
    Global(&'a mut HashMap<String, Value>),
}

impl VM {
    /// コード全体を走査して WhileStart / WhileEnd の対応を作る
    fn build_jump_map(&mut self, code: &[Instruction]) {
        self.jump_map.clear();
        let mut stack: Vec<usize> = Vec::new();
        for (i, instr) in code.iter().enumerate() {
            match instr {
                Instruction::WhileStart => stack.push(i),
                Instruction::WhileEnd => {
                    if let Some(start_idx) = stack.pop() {
                        self.jump_map.insert(start_idx, i);
                        self.jump_map.insert(i, start_idx);
                    } else {
                        // unmatched WhileEnd -> ignore / or panic if desired
                    }
                }
                _ => {}
            }
        }
        // 残った start は不整合だがここでは無視する
    }

    // 関数マップを構築
    fn build_func_map(&mut self, code: &[Instruction]) {
        self.func_map.clear();
        for (i, instr) in code.iter().enumerate() {
            if let Instruction::FuncStart(name, _) = instr {
                // 関数本体は FuncStart の次の命令から始まる想定
                self.func_map.insert(name.clone(), crate::vm_state::Function {
                    start_ip: i + 1,
                    arg_names: Vec::new(),
                });
            }
        }
    }

    /// 変数が存在するスコープ（可変参照）を取得する (変更なし)
    fn get_var_mut_info(&mut self, name: &str) -> Option<VarScope> {
        // 1. ローカルスコープ（現在のコールスタックの一番上）をチェック
        if let Some(frame) = self.call_stack.last_mut() {
            if frame.vars.contains_key(name) {
                // ローカルに存在する場合、HashMapの可変参照を渡す
                let map = &mut frame.vars as *mut HashMap<String, Value>;
                // 生ポインタを使って、ライフタイムの問題を回避しつつ参照を取得
                // 安全性: ローカルスコープとグローバルスコープが同時に可変参照されないことを保証
                unsafe { return Some(VarScope::Local(&mut *map)); }
            }
        }
        
        // 2. グローバルスコープをチェック
        if self.global_vars.contains_key(name) {
            let map = &mut self.global_vars as *mut HashMap<String, Value>;
            unsafe { return Some(VarScope::Global(&mut *map)); }
        }
        
        None
    }

    /// バイトコードを実行します
    pub fn run(&mut self, code: &[Instruction]) {
        // 実行前にジャンプマップと関数マップを構築
        self.build_jump_map(code);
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
                Instruction::FuncEnd => {} 
                _ => break, // 関数定義以外の命令に遭遇したら、そこがメインプログラムの開始位置
            }
            ip += 1;
        }
        
        // --- メイン実行ループ ---
        while ip < code_len {
            let instr = &code[ip];
            
            match instr {
                // --- 関数定義の終端処理 ---
                Instruction::FuncEnd => {
                    // グローバルスコープからFuncEndに達した場合はプログラム終了
                    if let Some(frame) = self.call_stack.pop() {
                        ip = frame.return_ip;
                        continue;
                    } else {
                        ip = code_len;
                        continue;
                    }
                }
                
                // --- テーブル/値の生成・読み書き ---
                Instruction::NewTable => {
                    let table = Value::Table(Rc::new(RefCell::new(HashMap::new())));
                    self.stack.push(table);
                }

                Instruction::PushStr(s) => {
                    self.stack.push(Value::String(s.clone()));
                }
                Instruction::PushInt(i) => {
                    self.stack.push(Value::Int(*i));
                }
                Instruction::PushReal(r) => {
                    self.stack.push(Value::Real(*r));
                }
                Instruction::PushBool(b) => {
                    self.stack.push(Value::Bool(*b));
                }
                Instruction::PushMaybe => {
                    self.stack.push(Value::Maybe);
                }

                // 変数読み書き
                Instruction::LoadVar(name) => {
                    // 変数スコープから値を取り出してスタックへ push
                    if let Some(vscope) = self.get_var_mut_info(name) {
                        let val = match vscope {
                            VarScope::Local(map) => map.get(name).cloned(),
                            VarScope::Global(map) => map.get(name).cloned(),
                        };
                        if let Some(value) = val {
                            self.stack.push(value);
                        } else {
                            panic!("Undefined variable: {}", name);
                        }
                    } else {
                        panic!("Undefined variable: {}", name);
                    }
                }

                Instruction::StoreVar(name) => {
                    // スタックから値を取得
                    let value = self.stack.pop().expect("StoreVar: stack underflow");
                    
                    // スコープの解決
                    if let Some(mut var_info) = self.get_var_mut_info(name) {
                        // 既存の変数を更新
                        match var_info {
                            VarScope::Local(vars) => {
                                vars.insert(name.clone(), value);
                            }
                            VarScope::Global(vars) => {
                                vars.insert(name.clone(), value);
                            }
                        }
                    } else if let Some(frame) = self.call_stack.last_mut() {
                        // ローカルスコープに新しい変数を定義
                        frame.vars.insert(name.clone(), value);
                    } else {
                        // グローバルスコープに新しい変数を定義
                        self.global_vars.insert(name.clone(), value);
                    }
                }

                // メンバー代入: コンパイラは (base(table), value) を push -> StoreMember
                Instruction::StoreMember(member) => {
                    if self.stack.len() < 2 {
                        panic!("StoreMember: stack underflow (need table,value) - stack={:?}", self.stack);
                    }
                    let value = self.stack.pop().expect("StoreMember: missing value");
                    let table_val = self.stack.pop().expect("StoreMember: missing table");
                    match table_val {
                        Value::Table(rc_map) => {
                            rc_map.borrow_mut().insert(Value::String(member.clone()), value);
                            // テーブルは Rc なので clone してスタックに戻す（同じインスタンスを共有）
                            self.stack.push(Value::Table(rc_map.clone()));
                        }
                        other => panic!("StoreMember applied to non-table value: {:?}", other),
                    }
                }

                // StoreIndex: compiler emits (table, index, value) -> pop value, index, table
                Instruction::StoreIndex => {
                    if self.stack.len() < 3 {
                        panic!("StoreIndex: stack underflow (need table,index,value) - stack={:?}", self.stack);
                    }
                    let value_val = self.stack.pop().expect("StoreIndex: missing value");
                    let index_val = self.stack.pop().expect("StoreIndex: missing index");
                    let table_val = self.stack.pop().expect("StoreIndex: missing table");

                    match table_val {
                        Value::Table(rc_map) => {
                            // そのまま Value をキーに使う（Value に Hash/Eq 実装がある前提）
                            rc_map.borrow_mut().insert(index_val, value_val);
                            // 更新したテーブルをスタックに戻す
                            self.stack.push(Value::Table(rc_map.clone()));
                        }
                        other => panic!("StoreIndex: expected Table, got {:?}", other),
                    }
                }

                // --- キャスト代入 (<<) ---
                Instruction::CastStore(name) => {
                    let source_val = self.stack.pop().expect("Stack underflow: CastStore source value");
                    
                    // 変数が存在するスコープを取得
                    if let Some(mut scope) = self.get_var_mut_info(name) {
                        
                        // 1. 代入先の現在の値を取得
                        let target_val_placeholder = match &mut scope {
                            VarScope::Local(map) => map.get(name).cloned().unwrap(),
                            VarScope::Global(map) => map.get(name).cloned().unwrap(),
                        };
                        
                        let target_type_name = target_val_placeholder.get_type_name(); 

                        // 3. キャストを実行
                        match source_val.try_cast(target_type_name) {
                            Ok(casted_val) => {
                                // 4. 成功したら代入。
                                match &mut scope {
                                    VarScope::Local(map) => { map.insert(name.clone(), casted_val); }
                                    VarScope::Global(map) => { map.insert(name.clone(), casted_val); }
                                }
                            }
                            Err(e) => {
                                panic!("Type error on cast assignment (<<) to {}: {}", target_type_name, e);
                            }
                        }
                    } else {
                        panic!("Runtime error: Variable not found for cast assignment: {}", name);
                    }
                }

                // --- メンバー/インデックス ロード ---
                Instruction::LoadMember(name) => {
                    // スタックからTableを取得し、Stringキー(name)でアクセス
                    let table_val = self.stack.pop().expect("LoadMember: Missing table");
                    
                    match table_val {
                        Value::Table(rc_table) => {
                            let table = rc_table.borrow();
                            let key = Value::String(name.clone());
                            
                            // 値を取得し、スタックに戻す。存在しない場合は Value::Maybe を返す。
                            let loaded_val = table.get(&key)
                                .cloned()
                                .unwrap_or(Value::Maybe); 
                            
                            self.stack.push(loaded_val);
                        }
                        _ => panic!("LoadMember requires a Table value on the stack, got {:?}", table_val),
                    }
                }
                Instruction::LoadIndex => {
                    // スタックトップから順に: Index, Table
                    let index = self.stack.pop().expect("LoadIndex: Missing index");
                    let table_val = self.stack.pop().expect("LoadIndex: Missing table");

                    match table_val {
                        Value::Table(rc_table) => {
                            let table = rc_table.borrow();
                            
                            // 値を取得し、スタックに戻す。存在しない場合は Value::Maybe を返す。
                            let loaded_val = table.get(&index)
                                .cloned()
                                .unwrap_or(Value::Maybe); 

                            self.stack.push(loaded_val);
                        }
                        _ => panic!("LoadIndex requires a Table value on the stack, got {:?}", table_val),
                    }
                }

                // --- 算術演算 (変更なし) ---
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
                
                // --- 比較演算/論理演算 (変更なし) ---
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
                            // Tableの比較はインスタンス比較であるべき
                            (Value::Table(a), Value::Table(b)) => Rc::ptr_eq(a, b), 
                            (Value::Maybe, Value::Maybe) => true,
                            _ => false, // 異なる型は等しくない
                        }),
                        Instruction::Neq => Value::Bool(match (&lhs, &rhs) {
                            (Value::Int(a), Value::Int(b)) => a != b,
                            (Value::Real(a), Value::Real(b)) => a != b,
                            (Value::Bool(a), Value::Bool(b)) => a != b,
                            (Value::String(a), Value::String(b)) => a != b,
                            (Value::Table(a), Value::Table(b)) => !Rc::ptr_eq(a, b), 
                            (Value::Maybe, Value::Maybe) => false,
                            _ => true, // 異なる型は等しくない
                        }),
                        // 論理演算
                        Instruction::And => match (lhs, rhs) {
                            (Value::Bool(a), Value::Bool(b)) => Value::Bool(a && b),
                            _ => panic!("And operator requires two booleans"),
                        },
                        Instruction::Or => match (lhs, rhs) {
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
                
                // --- 入出力 (変更なし) ---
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
                
                // --- 制御フロー (変更なし) ---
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
                
                Instruction::ForCond => {
                    self.loop_jump_stack.push(ip); // ForCondのIPを格納 (ジャンプ先として利用)
                    
                    let condition = self.stack.pop().expect("Stack underflow: ForCond requires condition");
                    let cond_bool = match condition {
                        Value::Bool(b) => b,
                        _ => panic!("ForCond requires a boolean on the stack"),
                    };
                    
                    if !cond_bool {
                        let mut depth = 1;
                        let mut ip_search = ip; 
                        
                        while depth > 0 {
                            ip_search += 1;
                            if ip_search >= code_len { panic!("ForCond without matching ForEnd"); }
                            match &code[ip_search] {
                                Instruction::ForCond => depth += 1,
                                Instruction::ForEnd => {
                                    if depth == 1 { 
                                        ip = ip_search; // ForEnd の命令自体へジャンプ
                                        break; 
                                    } else {
                                        depth -= 1;
                                    }
                                }
                                _ => {}
                            }
                        }
                        
                        let loop_start_ip_index = self.loop_jump_stack.iter().rposition(|&p| 
                            matches!(code[p], Instruction::ForCond)
                        ).expect("ForCond exit: No matching ForCond IP in stack");
                        self.loop_jump_stack.remove(loop_start_ip_index);
                        
                        continue; 
                    }
                }
                Instruction::ForStep => {}
                
                Instruction::ForEnd => {
                    let condition = self.stack.pop().expect("Stack underflow: Missing loop condition result before ForEnd. The condition check (Lt/Gt/etc.) must precede ForEnd.");
                    let cond_bool = match condition {
                        Value::Bool(b) => b,
                        _ => panic!("ForEnd requires a boolean on the stack"),
                    };

                    let loop_start_ip_index = self.loop_jump_stack.iter().rposition(|&p| 
                        matches!(code[p], Instruction::ForCond)
                    ).expect("ForEnd without matching ForCond in loop_jump_stack");
                    
                    if cond_bool {
                        let for_cond_ip = self.loop_jump_stack[loop_start_ip_index];
                        // 条件チェックの開始位置である ForCond 命令自体へジャンプバック
                        ip = for_cond_ip; 
                        continue;
                    } else {
                        self.loop_jump_stack.remove(loop_start_ip_index);
                    }
                }
                
                // --- 脱出命令 ---
                Instruction::Break => {
                    // 検索: 現在 ip より前にある WhileStart のうち、start < ip < end を満たす最も近い start
                    let mut found: Option<(usize, usize)> = None; // (start, end)
                    for (start, end) in self.jump_map.iter().filter(|(k, _)| {
                        // filter only start->end entries (start < end)
                        let s = **k;
                        if let Some(e) = self.jump_map.get(&s) {
                            s < *e
                        } else {
                            false
                        }
                    }) {
                        let s = *start;
                        let e = *end;
                        if s < ip && ip < e {
                            // choose the inner-most (largest s)
                            match found {
                                None => found = Some((s, e)),
                                Some((fs, _)) => if s > fs { found = Some((s, e)) },
                            }
                        }
                    }
                    if let Some((_, end_idx)) = found {
                        ip = end_idx + 1;
                        continue;
                    } else {
                        panic!("Break: matching WhileStart/WhileEnd not found for ip {}", ip);
                    }
                }
                Instruction::Smash => {
                    // 現在位置を含む関数の先頭を探す（FuncStart を遡る）
                    let mut func_start = 0usize;
                    if ip > 0 {
                        let mut j = ip;
                        while j > 0 {
                            j -= 1;
                            if let Instruction::FuncStart(_, _) = &code[j] {
                                func_start = j;
                                break;
                            }
                        }
                    }

                    // 関数内で、現在位置を包む「最も外側の WhileStart」を逆方向に探索して見つける
                    let mut depth: usize = 0;
                    let mut outer_start: Option<usize> = None;
                    let mut k = ip;
                    while k > func_start {
                        k -= 1;
                        match &code[k] {
                            Instruction::WhileEnd => depth += 1,
                            Instruction::WhileStart => {
                                if depth == 0 {
                                    // depth==0 の WhileStart は現在位置を包含する最も外側の候補（更新してさらに遡るとより外側を見つけられる）
                                    outer_start = Some(k);
                                } else {
                                    depth -= 1;
                                }
                            }
                            _ => {}
                        }
                    }

                    // 見つかった最も外側の WhileStart に対応する WhileEnd を前方探索で見つけてジャンプ
                    if let Some(start_idx) = outer_start {
                        let mut d2: usize = 0;
                        let mut m = start_idx + 1;
                        let mut found_end: Option<usize> = None;
                        while m < code_len {
                            match &code[m] {
                                Instruction::WhileStart => d2 += 1,
                                Instruction::WhileEnd => {
                                    if d2 == 0 {
                                        found_end = Some(m);
                                        break;
                                    } else {
                                        d2 -= 1;
                                    }
                                }
                                Instruction::FuncEnd => break, // 関数外に出たら中止
                                _ => {}
                            }
                            m += 1;
                        }

                        if let Some(end_idx) = found_end {
                            // WhileEnd の次命令へ移動して続行
                            ip = end_idx + 1;
                            continue;
                        } else {
                            panic!("Smash: matching WhileEnd not found for WhileStart at {}", start_idx);
                        }
                    } else {
                        // 関数内部で包むループが無ければ何もしない（すでに最上位）
                    }
                }
                
                // Through: n レベル分抜ける
                Instruction::Through(..) => {
                    let loop_start_ip_index = self.loop_jump_stack.iter().rposition(|&p| 
                        matches!(code[p], Instruction::WhileStart) || matches!(code[p], Instruction::ForCond)
                    ).expect("Through called outside of a loop");
                    
                    ip = self.loop_jump_stack[loop_start_ip_index];
                    continue;
                }
                
                // --- 関数関連の命令 ---
                Instruction::Call(name, num_args) => {
                    if let Some(func_meta) = self.func_map.get(name) {
                        // 呼び出し時のスタックベース（引数は既にスタックに積まれている想定）
                        let stack_base = if self.stack.len() >= (*num_args as usize) {
                            self.stack.len() - (*num_args as usize)
                        } else {
                            0
                        };

                        // **[FIX]** 引数はスタックに残したまま、フレームだけ作成
                        // StoreVar命令が引数をスタックから取り出して変数に格納する
                        let frame = Frame {
                            return_ip: ip + 1,        // 呼出し元に戻るIP
                            _stack_base: stack_base,  // スタックを復元する基準
                            vars: HashMap::new(),     // ローカル変数テーブル（空で開始）
                        };

                        self.call_stack.push(frame);
                        // ジャンプ先へ移動（関数本体の先頭）
                        ip = func_meta.start_ip;
                        continue;
                    } else {
                        panic!("Undefined function call: {}", name);
                    }
                }

                // 関数の return（通常の戻り)
                Instruction::ReturnVal => {
                    // 関数内で push されている戻り値を取り出す
                    let ret_val = self.stack.pop().expect("ReturnVal: missing return value");

                    // フレーム復元
                    let frame = self.call_stack.pop().expect("ReturnVal: call stack empty");
                    // スタックを呼び出し前の状態に戻す（念のため）
                    while self.stack.len() > frame._stack_base {
                        self.stack.pop();
                    }
                    // 呼び出し元に戻り値だけを残す
                    self.stack.push(ret_val);
                    // 命令ポインタを戻す
                    ip = frame.return_ip;
                    continue;
                }

                // カバー漏れ防止のデフォルトハンドラ
                _ => {
                    // 未処理の命令が来たら無視する（必要ならデバッグ出力を追加）
                    // e.g. println!("Unhandled instruction at ip {}: {:?}", ip, instr);
                }
            } // match instr
            ip += 1;
        }
        
        // プログラム終了後のスタックの内容を表示 (デバッグ用)
        if !self.stack.is_empty() {
            println!("\n--- Program finished. Final stack state ---\nRemaining values on stack:");
            for val in &self.stack {
                println!("{}", val);
            }
        }
    }
}