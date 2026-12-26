//! The command table: every entry says what it does, in a schema hosts accept, and names a command there is.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use common::*;
use kition_kit::testing;
use kition_music_model::catalogue::{OF_THE_DOCUMENT, commands};
use serde_json::{Value, json};

#[test]
fn every_command_says_what_it_does() {
    testing::check_commands(&commands(true, true), &[]).unwrap();
    testing::check_id_params(&commands(true, true), &[]).unwrap();
}

#[test]
fn schemas_are_ones_hosts_accept() {
    for command in commands(true, true) {
        kition_kit::schema::validate(command.schema.as_ref().unwrap()).unwrap_or_else(|why| panic!("{}: {why}", command.id));
        if let Some(output) = &command.output_schema {
            kition_kit::schema::validate_output(output).unwrap_or_else(|why| panic!("{}: {why}", command.id));
        }
    }
}

/// Every command of the table runs; those of the document are tested with it (`bindings/wasm`).
#[test]
fn every_command_exists() {
    let mut bench = Bench::new();
    for command in commands(true, true).into_iter().filter(|command| !OF_THE_DOCUMENT.contains(&command.id.as_str())) {
        let error = if command.mutates {
            bench.try_run(&command.id, json!({})).err().unwrap_or_default()
        } else {
            kition_music_model::read(&bench.model, &command.id, &json!({})).err().map(|error| error.to_string()).unwrap_or_default()
        };
        assert!(!error.contains("is not a command"), "{}: {error}", command.id);
    }
}

/// What a schema says is required is refused when it is missing, with its name.
#[test]
fn what_is_required_is_named_when_it_is_missing() {
    let mut bench = Bench::new();
    for command in commands(true, true)
        .into_iter()
        .filter(|command| command.mutates && !command.id.starts_with("edit.") && !OF_THE_DOCUMENT.contains(&command.id.as_str()))
    {
        let schema = command.schema.unwrap();
        let required: Vec<&String> =
            schema.as_object().unwrap().iter().filter(|(_, node)| node["required"] == Value::Bool(true)).map(|(name, _)| name).collect();
        if !required.is_empty() {
            let Err(error) = bench.try_run(&command.id, json!({})) else { panic!("{} runs without {required:?}", command.id) };
            assert!(required.iter().any(|name| error.contains(&format!("`{name}`"))), "{}: {error}", command.id);
        }
    }
}
