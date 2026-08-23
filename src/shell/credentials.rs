use std::io::{self, Write};

pub fn get_sudo_password() -> io::Result<String> {
    print!("🔑 [frusher] Enter sudo password to check APT updates: ");
    io::stdout().flush()?;
    let password = rpassword::read_password()?;
    Ok(password)
}
