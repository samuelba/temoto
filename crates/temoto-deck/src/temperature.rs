//! Temperatures, which are measured and kept in degrees Celsius.

use serde::{Deserialize, Serialize};

/// What a profile shows temperatures in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TemperatureUnit {
    #[default]
    Celsius,
    Fahrenheit,
}

impl TemperatureUnit {
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Celsius => "°C",
            Self::Fahrenheit => "°F",
        }
    }

    /// A temperature in this unit.
    pub fn degrees(self, celsius: f32) -> f32 {
        match self {
            Self::Celsius => celsius,
            Self::Fahrenheit => celsius * 1.8 + 32.0,
        }
    }

    /// What so many degrees of this unit are in Celsius.
    pub fn celsius(self, degrees: f32) -> f32 {
        match self {
            Self::Celsius => degrees,
            Self::Fahrenheit => (degrees - 32.0) / 1.8,
        }
    }

    /// The whole degrees a temperature is shown as.
    pub fn shown(self, celsius: f32) -> f32 {
        self.degrees(celsius).round()
    }

    /// Such as "61 °C".
    pub fn text(self, celsius: f32) -> String {
        format!("{:.0} {}", self.shown(celsius), self.symbol())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_temperature_reads_the_same_in_both_units() {
        let (celsius, fahrenheit) = (TemperatureUnit::Celsius, TemperatureUnit::Fahrenheit);
        assert_eq!(celsius.text(61.4), "61 °C");
        assert_eq!(fahrenheit.text(61.4), "143 °F");
        assert_eq!(fahrenheit.text(0.0), "32 °F");
        assert_eq!(fahrenheit.text(-40.0), "-40 °F");
        for degrees in [-40.0, 32.0, 158.0, 212.0] {
            let back = fahrenheit.degrees(fahrenheit.celsius(degrees));
            assert!((back - degrees).abs() < 0.001, "{degrees}");
        }
    }
}
