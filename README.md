# Boa Compiler

A compiler for the Boa language — **B**inary **O**perators **A**nd variables — built for a compilers course. Extends the Adder compiler with `let` bindings and binary arithmetic operators.

## Dependencies

- Rust (with Cargo)
- NASM (Netwide Assembler)
- `rustc` with `x86_64-apple-darwin` target (for linking the runtime)

## Building

```bash
cargo build
```

## Running

Compile a Boa program to assembly, then link and run it:

```bash
cargo run -- test/simple.snek test/simple.s   # compile to assembly
make test/simple.run                           # assemble + link
./test/simple.run                              # execute
```

Or in one step via Make:

```bash
make test/simple.run && ./test/simple.run
```

Run all tests:

```bash
make test
```

## Language

### Grammar

```
<expr> :=
  | <number>
  | <identifier>
  | (let ((<identifier> <expr>)+) <expr>)
  | (add1 <expr>)
  | (sub1 <expr>)
  | (+ <expr> <expr>)
  | (- <expr> <expr>)
  | (* <expr> <expr>)

<identifier> := [a-zA-Z][a-zA-Z0-9_-]*   (not a reserved word)
```

Reserved words: `let`, `add1`, `sub1`

### Semantics

- **Numbers**: 32-bit signed integers.
- **add1 / sub1**: Increment or decrement by 1.
- **Binary operators**: Evaluate left then right, then apply the operation. `(- a b)` computes `a - b`.
- **let**: Bindings are evaluated left-to-right; each binding is visible to subsequent ones and the body. Duplicate names within a single `let` are an error; shadowing across nested `let`s is allowed.

### Examples

| Program | Result |
|---------|--------|
| `42` | 42 |
| `(add1 (add1 5))` | 7 |
| `(+ (* 2 3) 3)` | 9 |
| `(- 10 3)` | 7 |
| `(let ((x 5)) (+ x x))` | 10 |
| `(let ((x 5) (y 6)) (+ x y))` | 11 |
| `(let ((x 10) (y (+ x 5))) (* x y))` | 150 |
| `(let ((a 1) (b 2)) (let ((c (+ a b))) (* c c)))` | 9 |
| `(let ((x 5)) (let ((x 10)) x))` | 10 (shadowing) |

## Error Handling

| Condition | Message |
|-----------|---------|
| Duplicate binding in same `let` | `Duplicate binding` |
| Unbound variable | `Unbound variable identifier <name>` |
| Invalid syntax | `Invalid` |
| Number out of i32 range | `Invalid` |

## Implementation Notes

- The compiler targets x86-64 and stores all local variables on the stack at negative offsets from `rsp` (8 bytes each, starting at `si=2` → offset `-16`).
- Binary operations spill the left operand to the stack before evaluating the right, so both operands can use `rax` freely.
- The environment is an immutable `im::HashMap<String, i32>` mapping variable names to their stack offsets. Persistent copies make nested scopes cheap and correct.

## Tests Included

| File | Program | Expected | Category |
|------|---------|----------|----------|
| `test/simple.snek` | `42` | 42 | literal |
| `test/add.snek` | `(add1 (add1 5))` | 7 | unary |
| `test/sub.snek` | `(sub1 (add1 5))` | 5 | unary |
| `test/negative.snek` | `-10` | -10 | literal |
| `test/max-int.snek` | `2147483647` | 2147483647 | boundary |
| `test/min-int.snek` | `-2147483648` | -2147483648 | boundary |
| `test/binop.snek` | `(+ (* 2 3) 3)` | 9 | binary op |
| `test/sub_order.snek` | `(- 10 3)` | 7 | binary op |
| `test/let_simple.snek` | `(let ((x 5)) (+ x x))` | 10 | let |
| `test/let_multi.snek` | `(let ((x 5) (y 6)) (+ x y))` | 11 | let |
| `test/let_chain.snek` | `(let ((x 10) (y (+ x 5))) (* x y))` | 150 | let |
| `test/nested.snek` | `(let ((a 1) (b 2)) (let ((c (+ a b))) (* c c)))` | 9 | nested let |
| `test/shadow.snek` | `(let ((x 5)) (let ((x 10)) x))` | 10 | shadowing |
| `test/error/dup_bind.snek` | `(let ((x 5) (x 6)) ...)` | `Duplicate binding` | error |
| `test/error/unbound.snek` | `(+ x 1)` | `Unbound variable identifier x` | error |

## Project Structure

```
src/main.rs          — compiler (parser + code generator)
runtime/start.rs     — Rust runtime that calls our_code_starts_here and prints the result
test/*.snek          — test programs
Makefile             — build rules
```
