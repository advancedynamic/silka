#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub months: Vec<Month>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Month {
    pub name: &'static str,
    pub income: f64,
    pub spending: f64,
}

impl Report {
    pub fn income(&self) -> f64 {
        self.months.iter().map(|m| m.income).sum()
    }

    pub fn spending(&self) -> f64 {
        self.months.iter().map(|m| m.spending).sum()
    }
}

/// Sample figures. Replace the body with a database query or an HTTP request:
/// it runs on a background thread, so it may block.
pub fn load() -> Result<Report, String> {
    let months = [
        ("Jan", 4200.0, 3100.0),
        ("Feb", 3900.0, 3300.0),
        ("Mar", 4600.0, 3000.0),
        ("Apr", 4400.0, 3600.0),
        ("May", 5100.0, 3400.0),
        ("Jun", 5200.0, 3900.0),
    ]
    .map(|(name, income, spending)| Month {
        name,
        income,
        spending,
    });
    Ok(Report {
        months: months.into(),
    })
}
