//! The moment, taken from outside so a test can hand in its own.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::{Error, Result};

/// The one thing [`crate::friction::emit`] cannot compute: the moment it is running.
///
/// A parameter rather than a call to the system clock, so a test pins the time and the
/// journal it asserts on is a value. The CLI passes [`SystemClock`].
pub trait Now {
    /// The current instant as RFC 3339 in UTC, ending in `Z`, as the envelope requires.
    fn rfc3339_utc(&self) -> String;
}

/// The machine's clock, read in UTC.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SystemClock;

impl Now for SystemClock {
    fn rfc3339_utc(&self) -> String {
        let millis = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(since) => i64::try_from(since.as_millis()).unwrap_or(i64::MAX),
            Err(before) => i64::try_from(before.duration().as_millis())
                .map(|m| -m)
                .unwrap_or(i64::MIN),
        };
        rfc3339_from_unix_millis(millis)
    }
}

/// Unix milliseconds as an RFC 3339 UTC timestamp.
///
/// The civil date comes from Howard Hinnant's `civil_from_days`, which is total over every
/// `i64` and needs no calendar table.
pub fn rfc3339_from_unix_millis(millis: i64) -> String {
    let seconds = millis.div_euclid(1_000);
    let sub = millis.rem_euclid(1_000);
    let days = seconds.div_euclid(86_400);
    let secs_of_day = seconds.rem_euclid(86_400);

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);

    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{sub:03}Z",
        secs_of_day / 3_600,
        (secs_of_day % 3_600) / 60,
        secs_of_day % 60,
    )
}

/// The `yyyy-mm` of an RFC 3339 UTC timestamp, or an error naming what the clock produced.
pub fn month_of(time: &str) -> Result<String> {
    let refused = || Error::Harness {
        problem: format!("the clock produced {time:?}, which is not an RFC 3339 UTC timestamp"),
    };
    let month = time.get(..7).ok_or_else(refused)?;
    let shaped = month.as_bytes().iter().enumerate().all(|(index, byte)| {
        if index == 4 {
            *byte == b'-'
        } else {
            byte.is_ascii_digit()
        }
    });
    if !shaped || !time.ends_with('Z') {
        return Err(refused());
    }
    Ok(month.to_owned())
}
