//! Fixed columns in AppKit points / Win32 logical pixels. Settings expand
//! below these rows. Hiding the secondary action never moves its neighbours.
pub const WIDTH: i32 = 486;
const EDGE: i32 = 16;
const PRIMARY: i32 = 112;
const HEIGHT: i32 = 32;
const GAP: i32 = 10;
type Frame = [i32; 4];

pub struct Rows {
    pub toggle: Frame,
    pub run: Frame,
    pub title: Frame,
    pub status: Frame,
    pub entry: Frame,
    pub remote: Frame,
}

const fn rows(
    top: i32,
    bottom: i32,
    title_width: i32,
    title_height: i32,
    status_height: i32,
    secondary: i32,
) -> Rows {
    let primary = WIDTH - EDGE - PRIMARY;
    let entry = primary - GAP - secondary;
    let status = EDGE + title_width + 4;
    Rows {
        toggle: [EDGE, top, 108, HEIGHT],
        run: [primary, top, PRIMARY, HEIGHT],
        title: [
            EDGE,
            bottom + (HEIGHT - title_height) / 2,
            title_width,
            title_height,
        ],
        status: [
            status,
            bottom + (HEIGHT - status_height) / 2,
            entry - GAP - status,
            status_height,
        ],
        entry: [entry, bottom, secondary, HEIGHT],
        remote: [primary, bottom, PRIMARY, HEIGHT],
    }
}

#[cfg(any(target_os = "macos", test))]
pub const MAC: Rows = rows(145, 188, 80, 20, 18, 106);
#[cfg(any(windows, test))]
pub const WINDOWS: Rows = rows(147, 196, 82, 24, 22, 104);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_columns_at_native_scales() {
        for (grid, compact, settings) in [(MAC, 238, 236), (WINDOWS, 250, 257)] {
            for dpi in [96, 120, 144, 168, 192] {
                let scale = |n: i32| (n * dpi + 48) / 96;
                let right = |f: Frame| scale(f[0]) + scale(f[2]);
                let center2 = |f: Frame| 2 * scale(f[1]) + scale(f[3]);
                assert_eq!(grid.title[0], grid.toggle[0]);
                assert_eq!(grid.run[2], grid.remote[2]);
                assert_eq!(right(grid.run), right(grid.remote));
                assert_eq!(grid.run[1], grid.toggle[1]);
                assert!(grid.run[1] + grid.run[3] < grid.remote[1]);
                assert!(grid.remote[1] + grid.remote[3] < compact.min(settings));
                for text in [grid.title, grid.status, grid.entry] {
                    assert!((center2(text) - center2(grid.remote)).abs() <= 2);
                }
                assert!(right(grid.title) < scale(grid.status[0]));
                assert!(right(grid.status) < scale(grid.entry[0]));
                assert!(right(grid.entry) < scale(grid.remote[0]));
                assert!(grid.status[2] >= 8 * 15);
            }
        }
    }
}
