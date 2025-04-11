use std::path::Path;

use errors::ImportError;
use tokio::{
    fs::File,
    io::{AsyncBufReadExt, BufReader},
};

use crate::Connection;

mod accounts;
mod errors;
mod movements;

pub async fn import(filename: &Path, pool: &Connection) -> Result<(), ImportError> {
    let file = File::open(filename)
        .await
        .map_err(|_| ImportError::FileNotFound)?;
    let buffer = BufReader::new(file);
    let mut lines = buffer.lines();

    let header = lines
        .next_line()
        .await
        .map_err(|_| ImportError::NoHeader)?
        .ok_or(ImportError::NoHeader)?;

    let mut frags = header.split(',');
    let _ = frags.next(); // it is "short" for both formats
    let field2 = frags.next();

    if field2 == Some("name") {
        accounts::import(&mut lines, pool).await
    } else if fileld2 == Some("date") {
        movements::import(&mut lines, connection).await
    } else {
        Err(ImportError::UnknownFormat)
    }
}
