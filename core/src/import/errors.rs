//! Errors during import

#[derive(thiserror::Error, Debug)]
pub enum ImportError {
    /// The file to be imported does not exist
    #[error("The file cannot be found.")]
    FileNotFound,

    /// The file does not contain a header
    #[error("The file does not contain a valid header.")]
    NoHeader,

    /// Not a valid format
    #[error("The file have an invalid format.")]
    UnknownFormat,

    /// Import concluded with errors
    #[error("Import concluded with errors.")]
    ImportErrors(Vec<ImportError>),

    /// Line does not contain an account information
    #[error("Line {0} does not contain account information.")]
    NoAccount(i32),

    /// Line does not contain a name
    #[error("Line {0} does not contain an account name.")]
    NoName(i32),

    /// Line does not contain a date
    #[error("Line {0} does not have a date.")]
    NoDate(i32),

    /// Line have a date, but it is invalid
    #[error("Line {0} have an invalid date.")]
    InvalidDate(i32),

    /// Line does not have a category
    #[error("Line {0} does not have a category.")]
    NoCategory(i32),

    /// Line does not have a valid credit value
    #[error("Line {0} does not have a credit value.")]
    InvalidCredit(i32),

    /// Line does not have a valid debit value
    #[error("Line {0} does not have a debit value.")]
    InvalidDebit(i32),

    /// Line has zero value for debit and credit
    #[error("Line {0} have empty values for credit and debit.")]
    EmptyValues(i32),

    /// The account in the line does not exist
    #[error("Line {0} have an account id that doesn't exist.")]
    AccoutDoesntExist(i32),
}
