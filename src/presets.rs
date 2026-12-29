use super::*;

const APPEARANCE: [usize; 15] = [12, 24, 8, 13, 14, 22, 23, 27, 28, 29, 30, 31, 32, 33, 34];
pub type Values = [usize; 15];

pub fn values(settings: Settings) -> Values {
    APPEARANCE.map(|field| settings.0[field])
}

pub fn fields(values: Values) -> impl Iterator<Item = (usize, usize)> {
    APPEARANCE.into_iter().zip(values)
}

fn directory() -> std::path::PathBuf {
    config::path().with_file_name("themes")
}

pub fn list() -> Vec<(String, Values)> {
    let mut themes = Vec::new();
    if let Ok(files) = std::fs::read_dir(directory()) {
        for file in files.flatten() {
            if file.path().extension().and_then(|ext| ext.to_str()) != Some("theme") {
                continue;
            }
            if let Ok(data) = std::fs::read_to_string(file.path()) {
                let Some((name, values)) = data.split_once('\n') else {
                    continue;
                };
                let Ok(mut values) = values
                    .split_whitespace()
                    .map(str::parse)
                    .collect::<Result<Vec<usize>, _>>()
                else {
                    continue;
                };
                if values.len() == 7 {
                    values.extend_from_slice(&self::values(Settings::default())[7..]);
                }
                if values.len() == 12 {
                    values.drain(7..9);
                    values.push(0);
                }
                if values.len() == 11 {
                    values.extend_from_slice(&self::values(Settings::default())[11..]);
                }
                if let Some(shape) = values.get_mut(9)
                    && *shape == 5
                {
                    *shape = 4;
                }
                let Ok(values): Result<Values, _> = values.try_into() else {
                    continue;
                };
                if values[0] < theme::THEMES.len()
                    && values[1..5].iter().all(|&color| color <= 0xffffff)
                    && values[5] <= 65
                    && values[6] <= 100
                    && values[7] <= 1
                    && values[8] <= 0xffffff
                    && values[9] <= 4
                    && values[10] <= 360
                    && (5..=60).contains(&values[11])
                    && (5..=60).contains(&values[12])
                    && values[13] <= 100
                    && values[14] <= 100
                {
                    themes.push((name.to_owned(), values));
                }
            }
        }
    }
    themes.sort_by_key(|(name, _)| name.to_lowercase());
    themes
}

fn file_key(name: &str) -> std::io::Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 32 || name.chars().any(char::is_control) {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let file: String = name
        .to_lowercase()
        .encode_utf16()
        .map(|unit| format!("{unit:04x}"))
        .collect();
    if file.len() > 240 {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    Ok(file)
}

pub fn delete(name: &str) -> std::io::Result<()> {
    std::fs::remove_file(directory().join(format!("{}.theme", file_key(name)?)))
}

pub fn copy(old: &str, name: &str, values: Values, rename: bool) -> std::io::Result<()> {
    let source = file_key(old)?;
    let target = file_key(name)?;
    if source == target && rename {
        return save(name, values);
    }
    if directory().join(format!("{target}.theme")).try_exists()? {
        return Err(std::io::ErrorKind::AlreadyExists.into());
    }
    save(name, values)?;
    if rename && let Err(error) = delete(old) {
        let _ = delete(name);
        return Err(error);
    }
    Ok(())
}

pub fn save(name: &str, values: Values) -> std::io::Result<()> {
    let file = file_key(name)?;
    let name = name.trim();
    let dir = directory();
    std::fs::create_dir_all(&dir)?;
    let target = dir.join(format!("{file}.theme"));
    let temporary = dir.join(format!("{file}.tmp"));
    std::fs::write(
        &temporary,
        format!("{name}\n{}", values.map(|v| v.to_string()).join(" ")),
    )?;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_REPLACE_EXISTING, MoveFileExW};
    let encode = |path: &std::path::Path| {
        path.as_os_str()
            .encode_wide()
            .chain([0])
            .collect::<Vec<_>>()
    };
    if unsafe {
        MoveFileExW(
            encode(&temporary).as_ptr(),
            encode(&target).as_ptr(),
            MOVEFILE_REPLACE_EXISTING,
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}
