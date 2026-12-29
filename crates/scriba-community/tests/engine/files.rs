//! Arquivos que não são um plugin, ou que mentem para o Scriba.

use super::*;

/// Um módulo com o que se pede dele, e `extra` no meio.
fn module(memory: &str, extra: &str, call: &str) -> Vec<u8> {
    let text = format!(
        r#"(module
            (import "scriba" "host_call" (func $ask (param i32 i32) (result i32)))
            (import "scriba" "host_read" (func $read (param i32)))
            (memory (export "memory") {memory})
            {extra}
            (func (export "scriba_alloc") (param i32) (result i32) i32.const 0)
            (func (export "scriba_call") (param i32 i32) (result i64) {call}))"#
    );
    wat::parse_str(text).unwrap()
}

fn load(wasm: &[u8]) -> Result<Engine, Failure> {
    Engine::new(
        wasm,
        Box::new(Notebook::default()),
        Limits::default(),
        Stop::default(),
    )
}

#[track_caller]
fn refused(wasm: &[u8], why: &str) {
    match load(wasm) {
        Err(Failure::Unfit(reason)) => assert!(reason.contains(why), "{reason}"),
        Err(other) => panic!("{other:?}"),
        Ok(_) => panic!("aceito"),
    }
}

#[track_caller]
fn crashes(call: &str, why: &str) {
    let mut engine = load(&module("1", "", call)).unwrap();
    match command(&mut engine, "x") {
        Err(Failure::Crashed(reason)) => assert!(reason.contains(why), "{reason}"),
        other => panic!("{other:?}"),
    }
}

/// O molde dos outros testes: com uma resposta certa, ele funciona.
#[test]
fn a_file_with_what_it_takes_is_accepted() {
    let wasm = module(
        "1",
        r#"(data (i32.const 65000) "{}")"#,
        "i64.const 0xfde800000002",
    );
    assert_eq!(
        command(&mut load(&wasm).unwrap(), "x"),
        Ok(Reply::default())
    );
}

#[test]
fn garbage_is_refused() {
    refused(b"\0asm\x01\0\0\0\xff\xff", "");
    refused(b"", "");
    refused(&vec![0; (10 << 20) + 1], "too large");
}

#[test]
fn only_scriba_can_be_imported() {
    let wasi = r#"(module
        (import "wasi_snapshot_preview1" "fd_write"
            (func (param i32 i32 i32 i32) (result i32)))
        (memory (export "memory") 1))"#;
    refused(&wat::parse_str(wasi).unwrap(), "fd_write");
}

#[test]
fn nothing_runs_on_load() {
    let start = "(func $forever (loop br 0)) (start $forever)";
    refused(&module("1", start, "i64.const 0"), "start");
}

#[test]
fn a_huge_memory_or_table_is_refused() {
    refused(&module("65536", "", "i64.const 0"), "");
    refused(&module("1", "(table 9000000 funcref)", "i64.const 0"), "");
}

/// Vinte memórias de 62 MB passariam, uma a uma, pelo limite de 64 MB.
#[test]
fn many_memories_are_refused() {
    let many = "(memory 1000)".repeat(20);
    refused(&module("1000", &many, "i64.const 0"), "memor");
}

#[test]
fn a_file_without_the_functions_is_refused() {
    let empty = wat::parse_str(r#"(module (memory (export "memory") 1))"#).unwrap();
    refused(&empty, "exported function");
    refused(&wat::parse_str("(module)").unwrap(), "memory");
}

#[test]
fn a_reply_outside_the_memory_is_a_failure() {
    crashes("i64.const 0xfffffff00000ffff", "outside the memory");
    crashes("i64.const 0x7fffffff", "too large");
}

#[test]
fn a_reply_that_makes_no_sense_is_a_failure() {
    crashes("i64.const 0x900000002", "");
}

#[test]
fn a_request_outside_the_memory_is_a_failure() {
    crashes(
        "(drop (call $ask (i32.const 0xfffffff0) (i32.const 100))) i64.const 0",
        "outside the memory",
    );
}

#[test]
fn an_answer_that_does_not_fit_is_a_failure() {
    crashes(
        "(drop (call $ask (i32.const 0) (i32.const 1)))
         (call $read (i32.const 65535)) i64.const 0",
        "does not fit",
    );
}
