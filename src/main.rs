use sexp::*;
use sexp::Atom::*;
use std::env;
use std::fs::File;
use std::io::prelude::*;

// im::HashMap gives us O(1) persistent copies — each let scope extends the
// parent env without mutating it, so inner scopes never corrupt outer ones.
use im::HashMap;

enum Op1 { Add1, Sub1 }
enum Op2 { Plus, Minus, Times }

enum Expr {
    Number(i32),
    Id(String),
    Let(Vec<(String, Expr)>, Box<Expr>),
    UnOp(Op1, Box<Expr>),
    BinOp(Op2, Box<Expr>, Box<Expr>),
}

// Reserved words cannot be used as identifiers because they are syntactic
// keywords — allowing them would make the grammar ambiguous.
const RESERVED: &[&str] = &["let", "add1", "sub1"];

fn parse_expr(s: &Sexp) -> Expr {
    match s {
        // Reject numbers outside i32 range — the language is defined over
        // 32-bit signed integers, so anything wider is a syntax error.
        Sexp::Atom(I(n)) => {
            if *n < i32::MIN as i64 || *n > i32::MAX as i64 { panic!("Invalid") }
            Expr::Number(*n as i32)
        }

        // A bare symbol is a variable reference; reject reserved words so
        // (let ((let 1)) let) doesn't silently produce wrong code.
        Sexp::Atom(S(name)) if !RESERVED.contains(&name.as_str()) =>
            Expr::Id(name.to_string()),

        Sexp::List(vec) => match &vec[..] {
            [Sexp::Atom(S(op)), e] if op == "add1" =>
                Expr::UnOp(Op1::Add1, Box::new(parse_expr(e))),

            [Sexp::Atom(S(op)), e] if op == "sub1" =>
                Expr::UnOp(Op1::Sub1, Box::new(parse_expr(e))),

            [Sexp::Atom(S(op)), e1, e2] if op == "+" =>
                Expr::BinOp(Op2::Plus,  Box::new(parse_expr(e1)), Box::new(parse_expr(e2))),

            [Sexp::Atom(S(op)), e1, e2] if op == "-" =>
                Expr::BinOp(Op2::Minus, Box::new(parse_expr(e1)), Box::new(parse_expr(e2))),

            [Sexp::Atom(S(op)), e1, e2] if op == "*" =>
                Expr::BinOp(Op2::Times, Box::new(parse_expr(e1)), Box::new(parse_expr(e2))),

            // The spec requires one-or-more bindings (`+`), so an empty
            // binding list is a syntax error rather than a no-op let.
            [Sexp::Atom(S(op)), Sexp::List(bindings), body] if op == "let" => {
                if bindings.is_empty() { panic!("Invalid") }
                let parsed_bindings = bindings.iter().map(parse_bind).collect();
                Expr::Let(parsed_bindings, Box::new(parse_expr(body)))
            }

            _ => panic!("Invalid"),
        },

        _ => panic!("Invalid"),
    }
}

fn parse_bind(s: &Sexp) -> (String, Expr) {
    match s {
        Sexp::List(vec) => match &vec[..] {
            // Reject reserved words as binding names for the same reason as
            // in parse_expr — they would shadow syntax and break parsing.
            [Sexp::Atom(S(name)), expr] if !RESERVED.contains(&name.as_str()) =>
                (name.to_string(), parse_expr(expr)),
            _ => panic!("Invalid"),
        },
        _ => panic!("Invalid"),
    }
}

// si (stack index) tracks the next free 8-byte slot below rsp.
// Slot 1 (offset -8) is reserved so si starts at 2, giving offset -16 for
// the first variable.  Each nested binding or binary-op temp bumps si by 1.
fn compile_to_instrs(e: &Expr, si: i32, env: &HashMap<String, i32>) -> String {
    match e {
        Expr::Number(n) =>
            format!("mov rax, {}", n),

        Expr::Id(name) =>
            match env.get(name) {
                Some(offset) => format!("mov rax, [rsp{}]", offset),
                None => panic!("Unbound variable identifier {}", name),
            },

        Expr::UnOp(Op1::Add1, e) =>
            format!("{}\nadd rax, 1", compile_to_instrs(e, si, env)),

        Expr::UnOp(Op1::Sub1, e) =>
            format!("{}\nsub rax, 1", compile_to_instrs(e, si, env)),

        Expr::BinOp(op, e1, e2) => {
            let offset = -8 * si;

            // Left operand is evaluated first (left-to-right semantics) and
            // spilled to the stack so the right operand can freely use rax.
            let left  = compile_to_instrs(e1, si, env);
            let save  = format!("{}\nmov [rsp{}], rax", left, offset);

            // Right operand gets si+1 so it doesn't overwrite the spill slot.
            let right = compile_to_instrs(e2, si + 1, env);

            let op_instr = match op {
                Op2::Plus  => format!("add rax, [rsp{}]", offset),
                Op2::Times => format!("imul rax, [rsp{}]", offset),
                // After right is in rax we need left - right, but the spill
                // holds left.  Swap via rbx so the subtraction is correct.
                Op2::Minus => format!(
                    "mov rbx, rax\nmov rax, [rsp{}]\nsub rax, rbx",
                    offset
                ),
            };

            format!("{}\n{}\n{}", save, right, op_instr)
        }

        Expr::Let(bindings, body) => {
            let mut new_env = env.clone();
            let mut instrs  = String::new();
            let mut curr_si = si;

            // A local set catches duplicates within this let only; shadowing
            // a name from an outer let is intentionally allowed by the spec.
            let mut seen = std::collections::HashSet::new();

            for (name, expr) in bindings {
                if !seen.insert(name.clone()) {
                    panic!("Duplicate binding");
                }

                let offset = -8 * curr_si;

                // Each binding is compiled with the env so far, so earlier
                // bindings in the same let are visible to later ones.
                instrs += &format!(
                    "{}\nmov [rsp{}], rax\n",
                    compile_to_instrs(expr, curr_si, &new_env),
                    offset
                );

                new_env  = new_env.update(name.clone(), offset);
                curr_si += 1;
            }

            format!("{}\n{}", instrs, compile_to_instrs(body, curr_si, &new_env))
        }
    }
}

fn main() -> std::io::Result<()> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        eprintln!("Usage: {} <input.snek> <output.s>", args[0]);
        std::process::exit(1);
    }

    let mut in_contents = String::new();
    File::open(&args[1])?.read_to_string(&mut in_contents)?;

    // unwrap here: a malformed s-expression is an unrecoverable input error.
    let expr = parse_expr(&parse(&in_contents).unwrap());
    let body = compile_to_instrs(&expr, 2, &HashMap::new());

    let asm = format!(
"section .text
global our_code_starts_here
our_code_starts_here:
{body}
  ret
"
    );

    File::create(&args[2])?.write_all(asm.as_bytes())?;
    Ok(())
}
