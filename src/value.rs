use std::fmt;
use std::f64;
use std::collections::HashMap;
use std::rc::Rc;
use std::cell::RefCell;

// -----------------------------------------------------------------------------
// Value型の定義と演算子の実装
// -----------------------------------------------------------------------------

/// VMのスタックや変数に格納されるすべての値を表す列挙型。
#[derive(Debug, Clone)]
pub enum Value {
    Int(i32),
    Real(f64),
    Bool(bool),
    String(String),
    // Tableバリアントを追加
    // Rc<RefCell<...>> を使用して、複数箇所から変更可能なテーブルを共有できるようにします
    Table(Rc<RefCell<HashMap<Value, Value>>>), 
    // Maybe (nil/undefined) 値を追加
    Maybe,
}

// 比較のために Value に Eq と Hash を実装する必要があります。
// Table はデフォルトでは Eq/Hash に適さないため、手動で実装します。

// Table型のバリアントは、内部ポインタのみを比較し、
// 再帰的なハッシュ化/比較は行いません（VMでは同一テーブルインスタンスの比較のみをサポートするため）。
impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Real(a), Value::Real(b)) => a == b,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::String(a), Value::String(b)) => a == b,
            // Table同士の比較: ポインタが等しい（同じインスタンスを指す）かチェック
            (Value::Table(a), Value::Table(b)) => Rc::ptr_eq(a, b),
            // Maybe同士の比較
            (Value::Maybe, Value::Maybe) => true,
            _ => false, // 異なる型は等しくない
        }
    }
}

// ValueをHashMapのキーとして使用するためにHashを実装
impl Eq for Value {}

use std::hash::{Hash, Hasher};

impl Hash for Value {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            Value::Int(n) => n.hash(state),
            // f64のハッシュ化にはビット表現を使用
            Value::Real(r) => r.to_bits().hash(state), 
            Value::Bool(b) => b.hash(state),
            Value::String(s) => s.hash(state),
            // Tableのハッシュ化: ポインタのアドレスをハッシュ化（一意性のため）
            Value::Table(t) => Rc::as_ptr(t).hash(state),
            // Maybeのハッシュ化
            Value::Maybe => 0.hash(state),
        }
    }
}


impl Value {
    /// 算術演算子: 加算 (Int/Realの型昇格とStringの連結をサポート)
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

    /// 算術演算子: 減算
    pub fn sub(&self, other: &Value) -> Value {
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => Value::Int(a - b),
            (Value::Int(a), Value::Real(b)) => Value::Real(*a as f64 - b),
            (Value::Real(a), Value::Int(b)) => Value::Real(a - *b as f64),
            (Value::Real(a), Value::Real(b)) => Value::Real(a - b),
            _ => panic!("Subtraction not supported for these types"),
        }
    }

    /// 算術演算子: 乗算
    pub fn mul(&self, other: &Value) -> Value {
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => Value::Int(a * b),
            (Value::Int(a), Value::Real(b)) => Value::Real(*a as f64 * b),
            (Value::Real(a), Value::Int(b)) => Value::Real(a * *b as f64),
            (Value::Real(a), Value::Real(b)) => Value::Real(a * b),
            _ => panic!("Multiplication not supported for these types"),
        }
    }

    /// 算術演算子: 除算 (整数/整数の結果が小数になる場合はRealに変換)
    pub fn div(&self, other: &Value) -> Value {
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => {
                if *b == 0 { panic!("Division by zero"); }
                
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

    /// 算術演算子: 剰余 (%) (常に正の解/数学的剰余)
    pub fn modulo(&self, other: &Value) -> Value {
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => {
                if *b == 0 { panic!("Modulo by zero"); }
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

    /// 算術演算子: 負の剰余 (-%) (Rustのデフォルト動作/負の解を許可)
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

    /// 算術演算子: 冪乗
    pub fn pow(&self, other: &Value) -> Value {
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => Value::Real((*a as f64).powi(*b)), 
            (Value::Int(a), Value::Real(b)) => Value::Real((*a as f64).powf(*b)),
            (Value::Real(a), Value::Int(b)) => Value::Real(a.powi(*b)),
            (Value::Real(a), Value::Real(b)) => Value::Real(a.powf(*b)),
            _ => panic!("Power operation not supported for these types"),
        }
    }

    pub fn get_type_name(&self) -> &'static str {
        match self {
            Value::Int(_) => "int",
            Value::Real(_) => "real",
            Value::Bool(_) => "bool",
            Value::String(_) => "string",
            Value::Table(_) => "table",
            Value::Maybe => "maybe",
        }
    }
    // -------------------------------------------------------------------------
    // キャスト代入 (<<) 用ロジック
    // -------------------------------------------------------------------------

    /// 値をターゲットの宣言型に変換しようと試みる (<< 演算子)
    /// 
    /// # Arguments
    /// * `target_type` - 代入先の変数の宣言型 ("int", "bool" など)
    pub fn try_cast(&self, target_type: &str) -> Result<Value, String> {
        match target_type {
            "int" => self.to_int(),
            "real" => self.to_real(),
            "string" => self.to_string_cast(),
            "bool" => self.to_bool(),
            // Table, Maybe へのキャストはここでは未サポートとしてエラーを返す
            _ => Err(format!("Unsupported target type for cast: {}", target_type)),
        }
    }

    /// Int型へのキャスト (仕様: real, string, bool(0以外true))
    fn to_int(&self) -> Result<Value, String> {
        match self {
            Value::Int(i) => Ok(Value::Int(*i)),
            Value::Real(r) => Ok(Value::Int(*r as i32)), // 切り捨て
            Value::Bool(b) => Ok(Value::Int(if *b { 1 } else { 0 })),
            Value::String(s) => match s.parse::<i32>() {
                Ok(i) => Ok(Value::Int(i)),
                Err(_) => Err(format!("Cannot cast string '{}' to int: Invalid format", s)),
            },
            _ => Err(format!("Cannot cast {:?} to int", self)),
        }
    }

    /// Real型へのキャスト (仕様: int, string)
    fn to_real(&self) -> Result<Value, String> {
        match self {
            Value::Int(i) => Ok(Value::Real(*i as f64)),
            Value::Real(r) => Ok(Value::Real(*r)),
            Value::String(s) => match s.parse::<f64>() {
                Ok(r) => Ok(Value::Real(r)),
                Err(_) => Err(format!("Cannot cast string '{}' to real: Invalid format", s)),
            },
            _ => Err(format!("Cannot cast {:?} to real", self)),
        }
    }

    /// Bool型へのキャスト (仕様: int(0以外true), string)
    fn to_bool(&self) -> Result<Value, String> {
        match self {
            Value::Int(i) => Ok(Value::Bool(*i != 0)), // 0以外は true
            Value::Bool(b) => Ok(Value::Bool(*b)),
            Value::String(s) => Ok(Value::Bool(!s.is_empty())), // 非空文字列は true
            _ => Err(format!("Cannot cast {:?} to bool", self)),
        }
    }

    /// String型へのキャスト (すべての基本型から)
    fn to_string_cast(&self) -> Result<Value, String> {
        match self {
            Value::Int(i) => Ok(Value::String(i.to_string())),
            Value::Real(r) => Ok(Value::String(r.to_string())),
            Value::Bool(b) => Ok(Value::String(b.to_string())),
            Value::String(s) => Ok(Value::String(s.clone())),
            Value::Maybe => Ok(Value::String("maybe".to_string())), // Maybe to string
            Value::Table(_t) => {
                // Table to string: 配列としてアクセス可能な場合
                // ここでは単純なデバッグ表現を返すか、仕様に基づいたロジックが必要。
                // 暫定的にデバッグ表現を使用。
                Ok(Value::String(format!("{}", self)))
            }
        }
    }
}

/// Displayトレイトの実装 (Print命令用)
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Int(n) => write!(f, "{}", n),
            Value::Real(r) => write!(f, "{}", r),
            Value::Bool(b) => write!(f, "{}", b),
            Value::String(s) => write!(f, "{}", s),
            Value::Table(t) => {
                // Tableの中身を整形して表示 (簡単なデバッグ表示)
                let table_ref = t.borrow();
                write!(f, "{{")?;
                let mut first = true;
                for (key, val) in table_ref.iter() {
                    if !first { write!(f, ", ")?; }
                    write!(f, "{}: {}", key, val)?;
                    first = false;
                }
                write!(f, "}}")
            }
            Value::Maybe => write!(f, "maybe"),
        }
    }
}
