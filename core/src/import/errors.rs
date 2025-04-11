//! Errors during import

pub enum ImportError {
    /// The file to be imported does not exist
    FileNotFound,

    /// The file does not contain a header
    NoHeader,

    /// Not a valid format
    UnknownFormat,

    /// Import concluded with errors
    ImportErrors(Vec<ImportError>),

    /// Line does not contain an account information
    NoAccount(i32),

    /// Line does not contain a name
    NoName(i32),

    /// Line does not contain a date
    NoDate(i32),

    /// Line have a date, but it is invalid
    InvalidDate(i32),

    /// Line does not have a category
    NoCategory(i32),

    /// Line does not have a valid credit value
    InvalidCredit(i32),

    /// Line does not have a valid debit value
    InvalidDebit(i32),

    /// Line has zero value for debit and credit
    EmptyValues(i32),

    /// The account in the line does not exist
    AccoutDoesntExist(i32),
}
