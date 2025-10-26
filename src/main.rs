mod parser;
mod compiler;
mod value;    // 新しいValue定義
mod vm_state; // 新しいVMの状態定義 (VM構造体を含む)
mod vm_run;   // 新しいVMの実行ロジック

use std::fs;
use std::path::PathBuf;
use parser::{parse_program, Stmt};
use compiler::Compiler;
use vm_state::VM; // vm_state モジュールから VM 構造体をインポート
use std::env;

fn find_test_files(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let path = e.path();
            if path.is_dir() {
                out.extend(find_test_files(&path));
            } else if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
                if ext.eq_ignore_ascii_case("fctm") || ext.eq_ignore_ascii_case("factum") {
                    out.push(path);
                }
            }
        }
    }
    out
}

fn process_file(path: &PathBuf) {
    println!("--- Running file: {} ---", path.display());
    let source = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to read {}: {}", path.display(), e);
            return;
        }
    };

    let stmts: Vec<Stmt> = parse_program(&source);

    let mut compiler = Compiler::new();
    compiler.compile(&stmts);

    println!("bytecode:");
    for instr in &compiler.code {
        println!("{:?}", instr);
    }

    println!("result:");
    let mut vm = VM::new();
    vm.run(&compiler.code[..]);

    println!(); // 区切り
}

fn main() {
    println!("Current dir: {:?}", std::env::current_dir().unwrap());

    // コマンドライン引数を優先
    let args: Vec<String> = env::args().collect();

    // 指定されたファイル/ディレクトリを格納するベクタ
    let mut files: Vec<PathBuf> = Vec::new();

    if args.len() > 1 {
        let p = PathBuf::from(&args[1]);
        if p.is_dir() {
            files = find_test_files(&p);
            if files.is_empty() {
                eprintln!("No .fctm/.factum files found in directory: {}", p.display());
            }
        } else if p.is_file() {
            files.push(p);
        } else {
            eprintln!("Specified path does not exist: {}", p.display());
        }
    } else {
        // 引数が無ければ既存の testcases フォルダを探索
        let testcases_dir = std::path::Path::new("testcases");
        if testcases_dir.exists() && testcases_dir.is_dir() {
            files = find_test_files(testcases_dir);
        }
    }

    // ファイルが空ならフォールバックとして src/table.fctm を実行
    if files.is_empty() {
        let file_path = PathBuf::from("src/table.fctm");
        if file_path.exists() {
            process_file(&file_path);
        } else {
            eprintln!("No test files found and default file src/table.fctm missing.");
        }
    } else {
        for f in files {
            process_file(&f);
        }
    }
}
