// VMの状態、命令、フレーム構造を定義するファイル
use crate::value::Value;
use std::collections::HashMap;

// 関数メタ情報（バイトコード上の関数エントリを表す）
#[derive(Debug, Clone)]
pub struct Function {
    pub start_ip: usize,       // 関数本体開始位置（命令インデックス）
    pub arg_names: Vec<String> // 引数名リスト
}

// フレーム（関数呼び出しのスコープ）
#[derive(Debug)]
pub struct Frame {
    // 戻り先の命令ポインタ（呼び出し元へ戻る場所）
    pub return_ip: usize,
    // 呼び出し時のスタックベース（スタックを復元するため）
    pub _stack_base: usize,
    // ローカル変数テーブル
    pub vars: HashMap<String, Value>,
}

// 仮想マシン (VM)
#[derive(Debug)]
pub struct VM {
    pub stack: Vec<Value>,
    pub call_stack: Vec<Frame>,
    pub global_vars: HashMap<String, Value>,
    pub func_map: HashMap<String, Function>,
    pub jump_map: HashMap<usize, usize>, // while start <-> end マップ（双方向）
    pub loop_jump_stack: Vec<usize>, // ネストされたループ処理用スタック（各ループの開始IPを保持）
}

impl VM {
    // コンストラクタを追加してフィールドを初期化
    pub fn new() -> Self {
        VM {
            stack: Vec::new(),
            call_stack: Vec::new(),
            global_vars: HashMap::new(),
            func_map: HashMap::new(),
            jump_map: HashMap::new(),
            loop_jump_stack: Vec::new(),
        }
    }

    // ...existing code...
}
