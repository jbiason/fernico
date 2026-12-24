//! Import files: a list of entries for one account, such as a loan's payment schedule (PRD §9.4).
//!
//! Each line is `date<TAB>description<TAB>tags<TAB>income<TAB>expense<TAB>category`, with the date
//! as `YYYY-MM-DD`. The category, and the tab before it, can be left out, and any
//! fields after it are ignored. There is no header, and blank lines are ignored.

use chrono::{Datelike, NaiveDate};

use crate::{
    month::{MAX_YEAR, MIN_YEAR},
    tsv, Category, Description, Entry, Problem, Shortcut, Tags,
};

const FIELDS: usize = 6;

/// Parses an import file into entries for `account`, in file order.
///
/// Every line is checked, and all the problems are returned (with `file` and line numbers) if any
/// line is invalid. Whether the account exists is checked when the entries are added.
pub fn parse_import(
    text: &str,
    account: &Shortcut,
    file: &str,
) -> Result<Vec<Entry>, Vec<Problem>> {
    let mut entries = Vec::new();
    let mut problems = Vec::new();
    for (number, line) in tsv::numbered_lines(text) {
        let (fields, _) = tsv::split_fields::<FIELDS>(line);
        match parse_line(&fields, account) {
            Ok(entry) => entries.push(entry),
            Err(message) => problems.push(Problem::at(file, number, message)),
        }
    }
    if problems.is_empty() {
        Ok(entries)
    } else {
        Err(problems)
    }
}

fn parse_line(fields: &[&str; FIELDS], account: &Shortcut) -> Result<Entry, String> {
    let [date, description, tags, income, expense, category] = *fields;
    let date = date
        .parse::<NaiveDate>()
        .map_err(|_| format!("invalid date {date:?}: expected YYYY-MM-DD"))?;
    if !(MIN_YEAR..=MAX_YEAR).contains(&date.year()) {
        return Err(format!(
            "the date {date} is outside the supported years ({MIN_YEAR} to {MAX_YEAR})"
        ));
    }
    let description = Description::new(description).map_err(|e| e.to_string())?;
    let tags = Tags::parse(tags).map_err(|e| e.to_string())?;
    let (kind, amount) = tsv::kind_and_amount(income, expense)?;
    let category = Category::parse_optional(category).map_err(|e| e.to_string())?;
    Ok(Entry {
        date,
        account: account.clone(),
        description,
        tags,
        kind,
        amount,
        category,
        extra: String::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cents, Kind};

    fn loan() -> Shortcut {
        Shortcut::new("loan").unwrap()
    }

    #[test]
    fn parses_entries_in_file_order() {
        let text = "2027-02-10\tCar loan 2/24\tloan\t\t350.00\n\
                    \n\
                    2027-01-10\tCar loan 1/24\tloan,car\t\t350\r\n\
                    2026-12-20\tLoan\t\t8400,00\t\tVehicle/Loan\n";
        let entries = parse_import(text, &loan(), "loan.tsv").unwrap();
        let dates: Vec<String> = entries.iter().map(|e| e.date.to_string()).collect();
        assert_eq!(dates, ["2027-02-10", "2027-01-10", "2026-12-20"]);
        assert_eq!(entries[1].tags.to_string(), "loan,car");
        assert_eq!(entries[1].signed(), Cents::from(-35000));
        assert_eq!(entries[2].kind, Kind::Income);
        assert_eq!(entries[1].category, None);
        assert_eq!(
            entries[2].category,
            Some(Category::parse("Vehicle/Loan").unwrap())
        );
        assert!(entries.iter().all(|e| e.account == loan()));
    }

    #[test]
    fn reports_every_invalid_line() {
        let text = "2027-01-10\tFine\t\t\t1.00\n\
                    2027-02-30\tNo such day\t\t\t1.00\n\
                    10/03/2027\tWrong format\t\t\t1.00\n\
                    0999-01-01\tToo early\t\t\t1.00\n\
                    2027-04-10\t\t\t\t1.00\n\
                    2027-05-10\tBoth\t\t1.00\t1.00\n\
                    2027-06-10\tZero\t\t\t0\n\
                    2027-07-10\tMore fields\t\t\t1.00\tFun\textra\n\
                    bank\t2027-08-10\tAccount column\t\t\t1.00\n";
        let problems = parse_import(text, &loan(), "loan.tsv").unwrap_err();
        let found: Vec<String> = problems.iter().map(|p| p.to_string()).collect();
        assert_eq!(
            found,
            [
                "loan.tsv:2: invalid date \"2027-02-30\": expected YYYY-MM-DD",
                "loan.tsv:3: invalid date \"10/03/2027\": expected YYYY-MM-DD",
                "loan.tsv:4: the date 0999-01-01 is outside the supported years (1000 to 9999)",
                "loan.tsv:5: the description cannot be empty",
                "loan.tsv:6: an entry must have exactly one of income or expense",
                "loan.tsv:7: invalid value \"0\": the value must be greater than zero",
                "loan.tsv:9: invalid date \"bank\": expected YYYY-MM-DD",
            ]
        );
    }

    #[test]
    fn an_empty_file_has_no_entries() {
        assert_eq!(parse_import("\n \n", &loan(), "loan.tsv"), Ok(Vec::new()));
    }
}
