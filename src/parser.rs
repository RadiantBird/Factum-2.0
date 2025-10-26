use std::collections::HashMap; // <--- HashMapをインポート
// use crate::compiler::{Instruction}; // compiler.rs から Instruction をインポート
// ---------------------------------------------------------------------------
// 以下は以前のやり取りから推測される定義と修正を加えたExpr構造体とパーサー関数群です
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum Expr {
    Int(i32),
    Real(f64), // 浮動小数点数
    Bool(bool),
    Str(String),
    Maybe, // <-- 仕様書: maybe型
    Variable(String),
    UnaryOp(UnaryOp, Box<Expr>), // <-- 仕様書: not, -
    BinaryOp(Box<Expr>, BinOp, Box<Expr>),
    FuncCall(String, Vec<Expr>),
    Table(Vec<TableEntry>), // <-- 仕様書: table型リテラル
    MemberAccess(Box<Expr>, String), // <-- 仕様書: table.key
    IndexAccess(Box<Expr>, Box<Expr>), // <-- 仕様書: table[key]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BinOp {
    Add, Sub, Mul, Div, Mod, Pow,
    Eq, Neq, Lt, Gt, Leq, Geq,
    And, Or,
    NegMod,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnaryOp {
    Neg, // -
    Not, // not
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssignOp {
    Eq, // =
    AddEq, // +=
    SubEq, // -=
    MulEq, // *=
    DivEq, // /=
    LShiftEq, // << (仕様書: 型変換代入)
}

#[derive(Debug, Clone)]
pub enum TableEntry {
    ArrayValue(Expr), // { 1, 2, ... }
    DictValue { key: String, value: Expr }, // { key = value, ... }
}

#[derive(Debug)]
pub enum Stmt {
    // type, name, value, is_struct
    VarDecl(String, String, Expr, bool), // <-- 拡張: 型とstructフラグ
    Assign(AssignTarget, AssignOp, Expr), // <-- 修正: AssignTargetを使用
    ExprStmt(Expr),
    If(Expr, Vec<Stmt>, Vec<Stmt>),
    While(Expr, Vec<Stmt>),
    FuncDecl(String, Vec<String>, Vec<Stmt>),
    Return(Expr),
    // type, name, start, end, step, body
    For(String, String, Expr, Expr, Option<Expr>, Vec<Stmt>), // <-- 拡張: 型
    Break,
    Smash,
    Through(Expr),
}

// 代入の左辺値（L-value）を表すための新しいEnum
#[derive(Debug, Clone)]
pub enum AssignTarget {
    Variable(String),
    MemberAccess(Box<Expr>, String), // フィールドが未使用の場合、削除または使用するロジックを追加
    IndexAccess(Box<Expr>, Box<Expr>), // 同上
}

// マクロ定義: (引数名リスト, 本文)
type MacroDef = (Vec<String>, String);

pub struct Parser {
    tokens: Vec<String>,
    pos: usize,
}

impl Parser {
    // -----------------------------------------------------------------------
    // マクロプリプロセッサを組み込んだ新しい new 関数
    // -----------------------------------------------------------------------
    pub fn new(input: &str) -> Self {
        // 1. マクロを処理し、展開後のコードを取得
        let processed_input = Self::preprocess(input);
        
        // 2. 展開後のコードをトークン化
        let mut tokens = Vec::new();
        let mut i = 0;
        let chars: Vec<char> = processed_input.chars().collect();
        
        // 演算子と区切り文字のリスト
        let operators_and_punctuations = [
            // 二文字演算子
            "==", "!=", "<=", ">=", "&&", "||", "-%", "+=", "-=", "*=", "/=", "<<",
            // 一文字演算子/区切り文字
            "+", "-", "*", "/", "%", "^", "(", ")", "{", "}", "[", "]", ",", ":", "=", ";", "<", ">", ".",
        ];
        
        while i < chars.len() {
            // Skip whitespace
            if chars[i].is_whitespace() {
                i += 1;
                continue;
            }
            
            // Handle single-line comment --
            if i + 1 < chars.len() && chars[i] == '-' && chars[i + 1] == '-' {
                i += 2;
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
                continue;
            }

            // Handle multi-line comment -[[ ... ]]
            if i + 2 < chars.len() && chars[i] == '-' && chars[i + 1] == '[' && chars[i + 2] == '[' {
                i += 3;
                while i + 1 < chars.len() {
                    if chars[i] == ']' && chars[i + 1] == ']' {
                        i += 2;
                        break;
                    }
                    i += 1;
                }
                continue;
            }

            // Handle string literal (" or ')
            if chars[i] == '\"' || chars[i] == '\'' {
                let quote_char = chars[i];
                let start = i;
                i += 1;
                while i < chars.len() {
                    if chars[i] == '\\' && i + 1 < chars.len() {
                        i += 2; // skip escaped char
                    } else if chars[i] == quote_char {
                        i += 1; // include closing quote
                        break;
                    } else {
                        i += 1;
                    }
                }
                let s: String = chars[start..i].iter().collect();
                tokens.push(s);
                continue;
            }

            // Handle two-character operators/punctuations
            if i + 1 < chars.len() {
                let two_chars: String = chars[i..i+2].iter().collect();
                if operators_and_punctuations.iter().any(|&op| op == two_chars) {
                    tokens.push(two_chars);
                    i += 2;
                    continue;
                }
            }

            // Handle single-character operators/punctuations
            let current_char = chars[i];
            let single_char_op_punc = ['+', '-', '*', '/', '%', '^', '(', ')', '{', '}', '[', ']', ',', ':', '=', ';', '<', '>', '.'];
            if single_char_op_punc.contains(&current_char) {
                // 二文字としてマッチしなかった場合にのみ、一文字として扱う
                tokens.push(current_char.to_string());
                i += 1;
                continue;
            }

            // Parse number (Int or Real)
            if current_char.is_ascii_digit() {
                let mut seen_decimal = false;
                let start = i;
                i += 1;
                
                while i < chars.len() {
                    if chars[i].is_ascii_digit() {
                        i += 1;
                    } else if chars[i] == '.' && !seen_decimal && i + 1 < chars.len() && chars[i+1].is_ascii_digit() {
                        seen_decimal = true;
                        i += 1;
                    } else {
                        break;
                    }
                }
                let s: String = chars[start..i].iter().collect();
                tokens.push(s);
                continue;
            }

            // Handle identifier or keyword (Non-digit start, but must not be a symbol)
            let start = i;
            while i < chars.len() {
                let next_char = chars[i];
                
                // 識別子として許可される文字（英数字、アンダースコア）
                let is_valid_ident_char = next_char.is_alphanumeric() || next_char == '_';
                
                // 次の文字が区切り文字（空白、演算子、括弧など）の場合、識別子を終了
                let is_delimiter = next_char.is_whitespace() || 
                                   operators_and_punctuations.iter().any(|&op| op.starts_with(next_char)) ||
                                   single_char_op_punc.contains(&next_char);

                if !is_valid_ident_char || is_delimiter {
                    break;
                }
                i += 1;
            }
            
            if start == i {
                // 処理されていない文字がある場合 (例: '!' or '&' or invalid char)
                // この言語仕様では、上記のオペレータ・区切り文字リストでほとんどをカバーしているはず
                // ここでトークン化に失敗するとパーサー全体が停止するため、エラー処理を行うべきだが、一旦無視して進める
                i += 1; 
                continue; 
            }
            
            let s: String = chars[start..i].iter().collect();
            tokens.push(s);
        }
        Self { tokens, pos: 0 }
    }
    
    // -----------------------------------------------------------------------
    // マクロプリプロセッサ関数 (変更なし)
    // -----------------------------------------------------------------------
    fn preprocess(input: &str) -> String {
        let mut macros: HashMap<String, MacroDef> = HashMap::new();
        let mut lines = input.lines().collect::<Vec<_>>();
        let mut output_lines = Vec::new();

        // 1. マクロ定義を抽出
        lines.retain(|line| {
            // トリムされた行が #define で始まるかチェック
            let trimmed = line.trim();
            if trimmed.starts_with("#define") {
                let parts: Vec<&str> = trimmed.split_whitespace().collect();
                if parts.len() < 3 {
                    return false; // 不正な define は無視
                }
                
                let name_and_args = parts[1];
                let body_start = parts[0].len() + parts[1].len() + 2; // "#define NAME..." までの長さ
                
                // name_and_args (例: SQUARE(x)) をパース
                if let Some(open_paren) = name_and_args.find('(') {
                    let name = name_and_args[..open_paren].to_string();
                    let end_paren = name_and_args.find(')').unwrap_or(name_and_args.len());
                    
                    let arg_str = &name_and_args[open_paren + 1 .. end_paren];
                    let args: Vec<String> = arg_str.split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    
                    // マクロ本文は #define NAME(args) 以降のすべて
                    let body = line[body_start..].trim_start().to_string();
                    macros.insert(name, (args, body));
                } else {
                    // 引数なしマクロもサポート可能だが、ここでは単純化のため無視
                }
                return false; // #define 行は最終的なコードから除外
            }
            true // #define でない行は保持
        });

        // 2. マクロを展開
        for line in lines {
            let mut new_line = line.to_string();
            
            for (name, (args, body)) in &macros {
                // 正規表現ライブラリがないため、単純な文字列置換と引数の手動パースを行う
                // ここでは、マクロ名に続く `(` を探す
                let mut start_index = 0;
                while let Some(macro_call_pos) = new_line[start_index..].find(name) {
                    let call_start = start_index + macro_call_pos;
                    
                    // マクロ名の直後に開き括弧があるかチェック (関数形式マクロの呼び出し)
                    let check_pos = call_start + name.len();
                    if new_line[check_pos..].trim_start().starts_with('(') {
                        
                        // マクロ呼び出し全体をパースするための簡易ロジック
                        let mut paren_start = check_pos;
                        while new_line.chars().nth(paren_start).map(|c| c.is_whitespace()).unwrap_or(false) {
                            paren_start += 1;
                        }
                        // マクロの引数を囲む括弧をスキップ
                        let mut depth = 1;
                        let mut paren_end = paren_start + 1;
                        
                        // 引数リストの末尾を探す
                        while paren_end < new_line.len() {
                            match new_line.chars().nth(paren_end) {
                                Some('(') => depth += 1,
                                Some(')') => depth -= 1,
                                _ => {}
                            }
                            if depth == 0 { break; }
                            paren_end += 1;
                        }
                        
                        if depth == 0 { // 閉じ括弧が見つかった場合
                            let args_call_str = &new_line[paren_start + 1..paren_end];
                            let call_args: Vec<String> = args_call_str.split(',')
                                .map(|s| s.trim().to_string())
                                .collect();
                            
                            // 展開処理
                            let mut expanded_body = body.clone();
                            if call_args.len() == args.len() {
                                for (i, arg_name) in args.iter().enumerate() {
                                    // 引数を対応する呼び出し時の値で置換
                                    expanded_body = expanded_body.replace(arg_name, &call_args[i]);
                                }
                            } else {
                                // 引数の数が合わない場合は展開をスキップ (警告を出すべきだが、ここでは単純に)
                                start_index = paren_end + 1; // 次の検索開始位置
                                continue;
                            }
                            
                            // 元のマクロ呼び出し全体 (NAME(args)) を展開された本文で置き換え
                            let macro_call_end = paren_end + 1;
                            new_line.replace_range(call_start..macro_call_end, &expanded_body);
                            
                            // 置換後の文字列の長さが変わったため、次の検索は最初からやり直す
                            start_index = 0;
                            continue;
                        }
                    }
                    start_index = check_pos;
                }
            }
            output_lines.push(new_line);
        }

        output_lines.join("\n")
    }

    // -----------------------------------------------------------------------
    // 以降のメソッドはパーサーロジックの修正
    // -----------------------------------------------------------------------
    fn peek(&self) -> Option<&String> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<String> {
        let tok = self.tokens.get(self.pos).cloned();
        if tok.is_some() {
            self.pos += 1;
        }
        tok
    }

    fn expect(&mut self, expected: &str) -> bool {
        if self.peek().map(|s| s.as_str()) == Some(expected) {
            self.next();
            true
        } else {
            false
        }
    }
    
    fn is_type_keyword(s: &str) -> bool {
        matches!(s, "int" | "real" | "bool" | "string" | "table" | "maybe")
    }

    pub fn parse(&mut self) -> Vec<Stmt> {
        let mut stmts = Vec::new();
        while self.pos < self.tokens.len() {
            if self.peek().map(|s| s.as_str()) == Some("end") { 
                self.next(); // トップレベルで残った 'end' を消費し、変数としてパースされるのを防ぐ
                continue;
            }
            
            if let Some(stmt) = self.parse_stmt() {
                stmts.push(stmt);
            } else {
                // エラーが発生した場合、次のセミコロン、end、elseまでスキップ
                // これはロバストなエラー回復のための簡易的な実装です。
                while self.pos < self.tokens.len() {
                    let tok = &self.tokens[self.pos];
                    if tok == ";" || tok == "end" || tok == "else" {
                        break;
                    }
                    self.pos += 1;
                }
                if self.pos < self.tokens.len() && self.tokens[self.pos] == ";" {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            self.expect(";"); // セミコロンを消費（なくてもOK）
        }
        stmts
    }

    // 代入可能なターゲット (L-value) をパースして AssignTarget を返す。
    // 成功時はトークン位置を代入演算子の直前まで進める（演算子は消費しない）。
    pub fn parse_assign_target(&mut self) -> Option<AssignTarget> {
        let start_pos = self.pos;
        // parse_expr を利用して左辺を解析し、変換可能なら AssignTarget にする
        if let Some(expr) = self.parse_expr() {
            match expr {
                Expr::Variable(name) => Some(AssignTarget::Variable(name)),
                Expr::MemberAccess(base, member) => Some(AssignTarget::MemberAccess(base, member)),
                Expr::IndexAccess(base, index) => Some(AssignTarget::IndexAccess(base, index)),
                _ => {
                    // 左辺として不正 -> 位置を戻して None
                    self.pos = start_pos;
                    None
                }
            }
        } else {
            self.pos = start_pos;
            None
        }
    }

    // Stmt をパースする部分の修正: 代入はまず LHS を試し、続くトークンが代入演算子なら Assign とする
    pub fn parse_stmt(&mut self) -> Option<Stmt> {
        let tok = self.peek()?.as_str();

        match tok {
            "end" => return None,

            "struct" | "int" | "real" | "bool" | "string" | "table" | "maybe" => self.parse_var_decl(),
            "func" => self.parse_func(),
            "if" => self.parse_if(),
            "while" => self.parse_while(),
            "return" => self.parse_return(),
            "for" => self.parse_for(),
            "break" => {
                self.next();
                Some(Stmt::Break)
            }
            "smash" => {
                self.next();
                Some(Stmt::Smash)
            }
            "through" => {
                self.next();
                let expr = self.parse_expr()?;
                Some(Stmt::Through(expr))
            }
            _ => {
                // まず現在位置から代入左辺となりうる式を試しにパースする
                let start_pos = self.pos;
                if let Some(target) = self.parse_assign_target() {
                    // 左辺が取れた -> 次のトークンが代入演算子か確認
                    if let Some(op_tok) = self.peek() {
                        let maybe_op = match op_tok.as_str() {
                            "=" => Some(AssignOp::Eq),
                            "+=" => Some(AssignOp::AddEq),
                            "-=" => Some(AssignOp::SubEq),
                            "*=" => Some(AssignOp::MulEq),
                            "/=" => Some(AssignOp::DivEq),
                            "<<" => Some(AssignOp::LShiftEq),
                            _ => None,
                        };

                        if let Some(op) = maybe_op {
                            // 代入演算子を消費して RHS をパース
                            self.next(); // consume operator
                            if let Some(rhs) = self.parse_expr() {
                                return Some(Stmt::Assign(target, op, rhs));
                            } else {
                                // RHSが取れなければ元に戻す
                                self.pos = start_pos;
                            }
                        } else {
                            // 次のトークンが代入演算子でない -> LHS を式として扱うため位置を戻す
                            self.pos = start_pos;
                        }
                    } else {
                        self.pos = start_pos;
                    }
                }

                // 代入でなければ通常の式文を試す
                if let Some(expr) = self.parse_expr() {
                    return Some(Stmt::ExprStmt(expr));
                }
                None
            }
        }
    }
    
    fn parse_var_decl(&mut self) -> Option<Stmt> {
        let mut is_struct = false;
        if self.peek().map(|s| s.as_str()) == Some("struct") {
            self.next(); 
            is_struct = true;
        }

        let var_type = self.next()?;
        if !Self::is_type_keyword(&var_type) {
            // 型キーワードではない場合、位置を戻して None を返す
            if is_struct { self.pos -= 1; }
            self.pos -= 1;
            return None; 
        }
        
        if is_struct && var_type != "table" {
            // structはtableにしか適用できないという前提
            return None; 
        }

        let var_name = self.next()?;
        if !self.expect("=") { return None; }
        let expr = self.parse_expr()?;
        Some(Stmt::VarDecl(var_type, var_name, expr, is_struct))
    }

    fn parse_return(&mut self) -> Option<Stmt> {
        self.next()?;
        let expr = self.parse_expr()?;
        Some(Stmt::Return(expr))
    }

    fn parse_func(&mut self) -> Option<Stmt> {
        self.next()?;
        let name = self.next()?;
        if !self.expect("(") { return None; }
        let mut args = Vec::new();
        while self.peek()?.as_str() != ")" { // tok_str.as_str() で比較
            if !args.is_empty() {
                if !self.expect(",") { return None; }
            }
            
            let arg_type = self.next()?;
            if !Self::is_type_keyword(&arg_type) {
                 return None;
            }
            
            let arg_name = self.next()?;
            args.push(arg_name);
        }
        self.expect(")");
        if !self.expect(":") { return None; }
        
        let body = self.parse_block()?;
        
        if !self.expect("end") { return None; }
        
        Some(Stmt::FuncDecl(name, args, body))
    }
    
    fn parse_block(&mut self) -> Option<Vec<Stmt>> {
        let mut body = Vec::new();
        while let Some(tok) = self.peek() {
            if tok.as_str() == "end" || tok.as_str() == "else" {
                 break; 
            }
            
            // 内部で parse_stmt が失敗した場合、ループを終了させるのではなく
            // 適切なエラー処理/スキップを行うべきだが、ここでは単純に break
            if let Some(stmt) = self.parse_stmt() { 
                body.push(stmt); 
            } else if self.peek().map(|s| s.as_str()) != Some("end") && self.peek().map(|s| s.as_str()) != Some("else") {
                // parse_stmtがNoneを返したが、次のトークンが 'end' や 'else' でない場合はエラーとみなす
                return None;
            } else {
                // 'end' や 'else' の直前で parse_stmt が None を返した場合は、ブロック終了とみなす
                break;
            }
            
            self.expect(";");
        }
        Some(body)
    }

    fn parse_if(&mut self) -> Option<Stmt> {
        self.next()?;
        let cond = self.parse_expr()?;
        if !self.expect(":") { return None; }
        let then_block = self.parse_block()?;
        
        let mut else_block = Vec::new();
        if self.peek().map(|s| s.as_str()) == Some("else") {
            self.next();
            self.expect(":");
            else_block = self.parse_block()?;
        }

        if !self.expect("end") { return None; }
        
        Some(Stmt::If(cond, then_block, else_block))
    }

    fn parse_while(&mut self) -> Option<Stmt> {
        self.next()?;
        let cond = self.parse_expr()?;
        if !self.expect(":") { return None; }
        let body = self.parse_block()?;
        
        if !self.expect("end") { return None; }
        
        Some(Stmt::While(cond, body))
    }

    fn parse_for(&mut self) -> Option<Stmt> {
        self.next()?;
        
        let var_type = self.next()?;
        if !Self::is_type_keyword(&var_type) {
            return None;
        }
        let var_name = self.next()?;
        if !self.expect("=") { return None; }
        let start_expr = self.parse_expr()?;
        if !self.expect(",") { return None; }
        let end_expr = self.parse_expr()?;
        
        let mut step_expr = None;
        if self.expect(",") {
            step_expr = Some(self.parse_expr()?);
        }
        
        if !self.expect(":") { return None; }
        let body = self.parse_block()?;
        
        if !self.expect("end") { return None; }
        
        Some(Stmt::For(var_type, var_name, start_expr, end_expr, step_expr, body))
    }

    fn parse_expr(&mut self) -> Option<Expr> {
        self.parse_binary_expr(0)
    }

    fn parse_binary_expr(&mut self, min_prec: u8) -> Option<Expr> {
        let mut left = self.parse_unary_expr()?;
        loop {
            let op = match self.peek().map(|s| s.as_str()) {
                Some("+") => BinOp::Add,
                Some("-") => BinOp::Sub,
                Some("*") => BinOp::Mul,
                Some("/") => BinOp::Div,
                Some("%") => BinOp::Mod,
                Some("-%") => BinOp::NegMod,
                Some("^") => BinOp::Pow,
                Some("==") => BinOp::Eq,
                Some("!=") => BinOp::Neq,
                Some("<") => BinOp::Lt,
                Some(">") => BinOp::Gt,
                Some("<=") => BinOp::Leq,
                Some(">=") => BinOp::Geq,
                Some("and") => BinOp::And,
                Some("or") => BinOp::Or,
                _ => break,
            };
            let prec = Self::get_precedence(&op);
            if prec < min_prec { break; }
            self.next(); 
            
            let next_min_prec = if op == BinOp::Pow { prec } else { prec + 1 };
            
            let right = self.parse_binary_expr(next_min_prec)?;
            left = Expr::BinaryOp(Box::new(left), op, Box::new(right));
        }
        Some(left)
    }

    fn parse_unary_expr(&mut self) -> Option<Expr> {
        if let Some(tok) = self.peek() {
            match tok.as_str() {
                "-" => {
                    self.next();
                    let expr = self.parse_unary_expr()?;
                    return Some(Expr::UnaryOp(UnaryOp::Neg, Box::new(expr)));
                }
                "not" => {
                    self.next();
                    let expr = self.parse_unary_expr()?;
                    return Some(Expr::UnaryOp(UnaryOp::Not, Box::new(expr)));
                }
                _ => {}
            }
        }
        self.parse_postfix_expr()
    }
    
    fn parse_postfix_expr(&mut self) -> Option<Expr> {
        let mut expr = self.parse_primary()?;

        loop {
            match self.peek().map(|s| s.as_str()) {
                Some("(") => {
                    // 関数呼び出し: 識別子トークンが Expr::Variable でラップされている必要がある
                    let name = match expr {
                         Expr::Variable(name) => name,
                         _ => {
                             // Variable 以外の場合は関数呼び出しではないため、ループを抜ける
                             return Some(expr);
                         }
                    };
                    // FunctionCallをパースし、新しい expr として上書き
                    expr = self.parse_func_call_args(name)?;
                }
                Some(".") => {
                    self.next();
                    let member = self.next()?;
                    expr = Expr::MemberAccess(Box::new(expr), member);
                }
                Some("[") => {
                    self.next();
                    let index_expr = self.parse_expr()?;
                    if !self.expect("]") { return None; }
                    expr = Expr::IndexAccess(Box::new(expr), Box::new(index_expr));
                }
                _ => break,
            }
        }
        Some(expr)
    }


    fn parse_primary(&mut self) -> Option<Expr> {
        let tok_str = self.peek()?.clone();

        match tok_str.as_str() {
            "(" => {
                self.next();
                let expr = self.parse_expr()?;
                if !self.expect(")") { return None; }
                return Some(expr);
            }
            "{" => {
                self.next();
                return self.parse_table_literal();
            }
            _ => {}
        }
        
        self.next(); 

        if let Ok(v) = tok_str.parse::<i32>() { Some(Expr::Int(v)) }
        else if let Ok(v) = tok_str.parse::<f64>() { Some(Expr::Real(v)) }
        else if tok_str == "true" { Some(Expr::Bool(true)) }
        else if tok_str == "false" { Some(Expr::Bool(false)) }
        else if tok_str == "maybe" { Some(Expr::Maybe) }
        else if (tok_str.starts_with('\"') && tok_str.ends_with('\"')) ||
                (tok_str.starts_with('\'') && tok_str.ends_with('\'')) {
            
            let inner = &tok_str[1..tok_str.len()-1];
            let mut unescaped = String::new();
            let mut chars = inner.chars();
            while let Some(c) = chars.next() {
                if c == '\\' {
                    match chars.next() {
                        Some('n') => unescaped.push('\n'),
                        Some('r') => unescaped.push('\r'),
                        Some('t') => unescaped.push('\t'),
                        Some('\\') => unescaped.push('\\'),
                        Some('\"') => unescaped.push('\"'),
                        Some('\'') => unescaped.push('\''),
                        Some(other) => unescaped.push(other),
                        None => unescaped.push('\\'),
                    }
                } else {
                    unescaped.push(c);
                }
            }
            Some(Expr::Str(unescaped))
        } else {
            // ここまで来たら、残っているのは識別子（変数名）として扱う
            Some(Expr::Variable(tok_str))
        }
    }
    
    fn parse_table_literal(&mut self) -> Option<Expr> {
        let mut entries = Vec::new();

        if self.peek().map(|s| s.as_str()) == Some("}") {
            self.next();
            return Some(Expr::Table(entries));
        }

        loop {
            // パース開始位置を保存
            let start_pos = self.pos;
            
            let entry = {
                // キーワードチェックを伴うディクショナリ形式の試行 (例: key = value)
                // キーは型キーワードではない識別子である必要がある
                if let Some(tok1) = self.peek() {
                    let mut key_candidate_pos = self.pos;
                    
                    // 型キーワードがあればスキップ（struct int key = value の int のように）
                    if Self::is_type_keyword(tok1) {
                        key_candidate_pos += 1;
                    }
                    
                    // 次が識別子で、さらにその次が "=" であればディクショナリ形式と判断
                    if let Some(key_token) = self.tokens.get(key_candidate_pos) {
                        if !Self::is_type_keyword(key_token) && self.tokens.get(key_candidate_pos + 1).map(|s| s.as_str()) == Some("=") {
                            
                            // 型キーワードを消費 (もしあれば)
                            if key_candidate_pos != self.pos {
                                self.next();
                            }
                            
                            let key = self.next()?; // キー（識別子）を消費
                            self.next(); // "=" を消費
                            let value = self.parse_expr()?;
                            TableEntry::DictValue { key, value }

                        } else {
                            // ディクショナリ形式ではないと判断し、ArrayValueとしてパース
                            self.pos = start_pos; // 位置を戻す
                            let value = self.parse_expr()?;
                            TableEntry::ArrayValue(value)
                        }
                    } else {
                        // トークンが足りないため、ArrayValueとしてパース
                         self.pos = start_pos; // 位置を戻す
                         let value = self.parse_expr()?;
                         TableEntry::ArrayValue(value)
                    }

                } else {
                    return None; // トークンが尽きた
                }
            };
            entries.push(entry);

            if self.expect(",") {
                if self.peek().map(|s| s.as_str()) == Some("}") {
                    self.next();
                    break;
                }
                continue;
            } else if self.expect("}") {
                break;
            } else {
                return None;
            }
        }
        
        Some(Expr::Table(entries))
    }

    fn parse_func_call_args(&mut self, name: String) -> Option<Expr> {
        self.next()?; 
        let mut args = Vec::new();
        
        if self.peek().map(|s| s.as_str()) == Some(")") {
            self.next();
            return Some(Expr::FuncCall(name, args));
        }
        
        loop {
            args.push(self.parse_expr()?);
            if self.expect(",") {
                continue;
            } else if self.expect(")") {
                break;
            } else {
                return None;
            }
        }
        Some(Expr::FuncCall(name, args))
    }

    fn get_precedence(op: &BinOp) -> u8 {
        match op {
            BinOp::Or => 1,
            BinOp::And => 2,
            BinOp::Eq | BinOp::Neq | BinOp::Lt | BinOp::Gt | BinOp::Leq | BinOp::Geq => 3,
            BinOp::Add | BinOp::Sub => 4,
            BinOp::Mul | BinOp::Div | BinOp::Mod | BinOp::NegMod => 5,
            BinOp::Pow => 6,
        }
    }
}

pub fn parse_program(source: &str) -> Vec<Stmt> {
    let mut parser = Parser::new(source);
    parser.parse()
}
