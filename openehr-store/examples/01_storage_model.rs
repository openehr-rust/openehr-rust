//! Print the storage model every engine crate implements.
//!
//! ```sh
//! cargo run --example 01_storage_model
//! ```
//!
//! This crate has no database of its own. What it has is the model: the tables,
//! their columns in engine-neutral types, the indexes and the reason each one
//! exists. A dialect turns that into DDL; nothing in a dialect may add to it.
//!
//! The example needs no server and no engine crate. For a store that reads and
//! writes, run `01_store_a_record` in `openehr-sqlite`.

use openehr_store::{ColTy, SCHEMA_VERSION, TABLES};

fn main() {
    println!("schema version {SCHEMA_VERSION}\n");

    for table in TABLES {
        println!(
            "{}{}",
            table.name,
            if table.append_only {
                "  (append-only)"
            } else {
                ""
            }
        );
        for column in table.columns {
            println!(
                "  {:<28} {:<14} {}",
                column.name,
                format!("{:?}", column.ty),
                if column.nullable { "null" } else { "not null" }
            );
        }
        for index in table.indexes {
            println!(
                "  index {}{} on ({})",
                index.name,
                if index.unique { " unique" } else { "" },
                index.columns.join(", ")
            );
        }
        println!();

        // Two rules of the model, checked here against what was just printed.
        //
        // An index names columns its own table has, and never a column an
        // engine cannot search: canonical JSON and long text are stored, not
        // indexed.
        for index in table.indexes {
            for name in index.columns {
                let column = table
                    .columns
                    .iter()
                    .find(|c| c.name == *name)
                    .expect("an index names a column of its table");
                assert!(
                    !matches!(column.ty, ColTy::Json | ColTy::LongText),
                    "{}.{} is indexed and cannot be searched",
                    table.name,
                    column.name
                );
            }
        }
        // A stored instant is two columns: the text as written, which is
        // exact, and a UTC value derived from it, which may be absent because
        // a date known only to the month has no instant.
        for column in table.columns {
            if column.ty == ColTy::InstantUtc {
                assert!(
                    column.nullable,
                    "{}.{} is derived and must be nullable",
                    table.name, column.name
                );
            }
        }
    }
}
