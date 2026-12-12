fn main() -> std::io::Result<()> {
    ww_firmware_info::build::emit(std::io::stdout().lock())
}
