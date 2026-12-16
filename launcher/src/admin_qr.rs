//! The key of an authenticator application as a picture to scan, for the administration's first
//! set-up (`admin_door`): the address of the key ([`crate::totp::link`]) as a QR code, black on
//! white, each of its modules `module` pixels square, with the quiet zone a telephone expects.
use crate::i18n::trf;
use image::RgbaImage;

/// The quiet zone on each side of the code, in modules.
pub const QUIET: u32 = 4;

/// The QR code of the key of `secret` for `account`.
pub fn picture(secret: &[u8], account: &str, module: u32) -> Result<RgbaImage, String> {
    let link = crate::totp::link(secret, account);
    let code = qrcode::QrCode::with_error_correction_level(link.as_bytes(), qrcode::EcLevel::M)
        .map_err(|error| {
            trf(
                "The picture to scan could not be drawn ({error}).",
                &[("error", &error.to_string())],
            )
        })?;
    let modules = u32::try_from(code.width()).unwrap_or(u32::MAX);
    let module = module.max(1);
    let side = (modules + 2 * QUIET) * module;
    let (dark, light) = (image::Rgba([0, 0, 0, 255]), image::Rgba([255; 4]));
    let mut picture = RgbaImage::from_pixel(side, side, light);
    for (at, cell) in code.to_colors().into_iter().enumerate() {
        if cell.select(true, false) {
            let x = u32::try_from(at % code.width()).unwrap_or(0) + QUIET;
            let y = u32::try_from(at / code.width()).unwrap_or(0) + QUIET;
            for row in 0..module {
                for column in 0..module {
                    picture.put_pixel(x * module + column, y * module + row, dark);
                }
            }
        }
    }
    Ok(picture)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The picture is square, with the quiet zone a telephone expects and the three squares a
    /// scanner looks for at its corners, each module `module` pixels square.
    #[test]
    fn the_picture_has_its_quiet_zone_and_its_three_corners() {
        let secret = crate::totp::new_secret();
        let link = crate::totp::link(&secret, "Bastien Bourez");
        let modules =
            qrcode::QrCode::with_error_correction_level(link.as_bytes(), qrcode::EcLevel::M)
                .unwrap()
                .width() as u32;
        // A key's address is about 140 letters: one code holds it.
        assert!((21..=57).contains(&modules), "{modules} modules");
        let shot = picture(&secret, "Bastien Bourez", 3).unwrap();
        assert_eq!(
            shot.dimensions(),
            ((modules + 2 * QUIET) * 3, (modules + 2 * QUIET) * 3)
        );
        let dark =
            |x: u32, y: u32| shot.get_pixel(x * 3 + 1, y * 3 + 1) == &image::Rgba([0, 0, 0, 255]);
        // The quiet zone is white; each corner square is a dark ring, white inside, a dark heart.
        assert!(!dark(0, 0) && !dark(QUIET - 1, modules + QUIET));
        for (x, y) in [(0, 0), (modules - 7, 0), (0, modules - 7)] {
            assert!(dark(x + QUIET, y + QUIET), "the ring at {x},{y}");
            assert!(dark(x + QUIET + 4, y + QUIET) && dark(x + QUIET, y + QUIET + 4));
            assert!(
                !dark(x + QUIET + 1, y + QUIET + 1),
                "white inside at {x},{y}"
            );
            assert!(dark(x + QUIET + 2, y + QUIET + 2), "the heart at {x},{y}");
        }
        // Each module is a full square of pixels.
        let (x, y) = (QUIET * 3, QUIET * 3);
        assert_eq!(shot.get_pixel(x, y + 2), &image::Rgba([0, 0, 0, 255]));
        assert_eq!(shot.get_pixel(x + 2, y), &image::Rgba([0, 0, 0, 255]));
        // Asked for nothing, a module is one pixel.
        let tiny = picture(&secret, "Bastien Bourez", 0).unwrap();
        assert_eq!(
            tiny.dimensions(),
            (modules + 2 * QUIET, modules + 2 * QUIET)
        );
        assert!(tiny.get_pixel(0, 0) == &image::Rgba([255; 4]));
    }
}
