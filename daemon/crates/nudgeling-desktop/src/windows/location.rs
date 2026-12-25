//! The location service of Windows. It finds out by the wireless networks
//! around, else roughly by the internet address.

use windows::Devices::Geolocation::{GeolocationAccessStatus, Geolocator};
use windows::Win32::Foundation::E_ACCESSDENIED;

use crate::location::{Location, LocationError};

pub(crate) fn locate() -> Result<Location, LocationError> {
    ask().map_err(|err| {
        if err.code() == E_ACCESSDENIED {
            LocationError::NotAllowed
        } else {
            LocationError::Failed(err.to_string())
        }
    })?
}

fn ask() -> windows::core::Result<Result<Location, LocationError>> {
    // Newer versions of Windows ask the user here, once.
    if Geolocator::RequestAccessAsync()?.join()? != GeolocationAccessStatus::Allowed {
        return Ok(Err(LocationError::NotAllowed));
    }
    // The town is enough: the default accuracy.
    let found = Geolocator::new()?.GetGeopositionAsync()?.join()?;
    let at = found.Coordinate()?.Point()?.Position()?;
    Ok(Ok(Location {
        latitude: at.Latitude,
        longitude: at.Longitude,
    }))
}
