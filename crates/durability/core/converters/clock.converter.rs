const DATE_SPLIT: char = 'T';
const ZONE: char = 'Z';
const DATE_JOIN: char = '-';
const TIME_JOIN: char = ':';
const FRACTION: char = '.';
const MILLIS_DIGITS: usize = 3;
const SECOND_MS: u64 = 1000;
const MINUTE: u64 = 60;
const HOUR: u64 = 3600;
const DAY: u64 = 86_400;
const HOURS: u64 = 24;
const MONTHS: u64 = 12;
const LAST_DAY: u64 = 31;
const FEBRUARY: u64 = 2;
const MARCH_SHIFT: u64 = 3;
const MARCH_OFFSET: u64 = 9;
const MONTH_SPAN: u64 = 153;
const MONTH_ROUND: u64 = 2;
const MONTH_PARTS: u64 = 5;
const YEAR_DAYS: u64 = 365;
const LEAP_EVERY: u64 = 4;
const CENTURY: u64 = 100;
const ERA_YEARS: u64 = 400;
const FOUR_YEARS_DAYS: u64 = 1460;
const CENTURY_DAYS: u64 = 36_524;
const ERA_DAYS: u64 = 146_097;
const EPOCH_DAYS: u64 = 719_468;

fn dated(days: u64) -> (u64, u64, u64) {
    let (era, of_era) = (days / ERA_DAYS, days % ERA_DAYS);
    let leaps = of_era / FOUR_YEARS_DAYS + of_era / (ERA_DAYS - 1);
    let years = (of_era + of_era / CENTURY_DAYS - leaps) / YEAR_DAYS;
    let of_year = of_era + years / CENTURY - YEAR_DAYS * years - years / LEAP_EVERY;
    let from_march = (MONTH_PARTS * of_year + MONTH_ROUND) / MONTH_SPAN;
    let day = of_year - (MONTH_SPAN * from_march + MONTH_ROUND) / MONTH_PARTS + 1;
    let month = if from_march < MONTHS - FEBRUARY {
        from_march + MARCH_SHIFT
    } else {
        from_march - MARCH_OFFSET
    };
    let year = years + era * ERA_YEARS + u64::from(month <= FEBRUARY);
    (year, month, day)
}

#[must_use]
pub fn stamped(at_ms: u64) -> String {
    let seconds = at_ms / SECOND_MS;
    let (year, month, day) = dated(seconds / DAY + EPOCH_DAYS);
    let clock = seconds % DAY;
    let (hour, minute, second) = (clock / HOUR, clock / MINUTE % MINUTE, clock % MINUTE);
    let fraction = at_ms % SECOND_MS;
    format!(
        "{year:04}{DATE_JOIN}{month:02}{DATE_JOIN}{day:02}{DATE_SPLIT}{hour:02}{TIME_JOIN}{minute:02}{TIME_JOIN}{second:02}{FRACTION}{fraction:03}{ZONE}"
    )
}

fn number(digits: &str) -> Option<u64> {
    let is_plain = digits.bytes().all(|digit| digit.is_ascii_digit());
    is_plain.then(|| digits.parse().ok())?
}

fn three(text: &str, join: char) -> Option<[u64; 3]> {
    let parts: Option<Vec<u64>> = text.split(join).map(number).collect();
    parts?.try_into().ok()
}

fn days(year: u64, month: u64, day: u64) -> Option<u64> {
    let year = year.checked_sub(u64::from(month <= FEBRUARY))?;
    let from_march = if month > FEBRUARY {
        month - MARCH_SHIFT
    } else {
        month + MARCH_OFFSET
    };
    let (era, years) = (year / ERA_YEARS, year % ERA_YEARS);
    let of_year = (MONTH_SPAN * from_march + MONTH_ROUND) / MONTH_PARTS + day - 1;
    let of_era = years * YEAR_DAYS + years / LEAP_EVERY - years / CENTURY + of_year;
    era.checked_mul(ERA_DAYS)?
        .checked_add(of_era)?
        .checked_sub(EPOCH_DAYS)
}

#[must_use]
pub fn read_stamp(text: &str) -> Option<u64> {
    let (date, time) = text.strip_suffix(ZONE)?.split_once(DATE_SPLIT)?;
    let (clock, fraction) = time.split_once(FRACTION).unwrap_or((time, ""));
    let [year, month, day] = three(date, DATE_JOIN)?;
    let [hour, minute, second] = three(clock, TIME_JOIN)?;
    let is_held = (1..=MONTHS).contains(&month)
        && (1..=LAST_DAY).contains(&day)
        && hour < HOURS
        && minute < MINUTE
        && second <= MINUTE
        && fraction.bytes().all(|digit| digit.is_ascii_digit());
    if !is_held {
        return None;
    }
    let shown = fraction.get(..MILLIS_DIGITS).unwrap_or(fraction);
    let milli = number(&format!("{shown:0<MILLIS_DIGITS$}"))?;
    let seconds = days(year, month, day)?.checked_mul(DAY)? + hour * HOUR + minute * MINUTE;
    (seconds + second)
        .checked_mul(SECOND_MS)?
        .checked_add(milli)
}
