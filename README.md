# Starnet Remote

A Rust desktop companion for the Starnet 2080 Pro Max. The first version opens a local browser interface and can search the current Wi-Fi network for devices that answer standard SSDP discovery.

## Run on Windows 10

1. Install the Rust toolchain from [rustup.rs](https://rustup.rs/).
2. In this folder, run `cargo run --release`.
3. If the browser does not open automatically, visit `http://127.0.0.1:47680`.
4. Choose **Scan Wi-Fi**. Windows Firewall may ask to allow local-network access.

To build the executable without launching it, run `cargo build --release`. The binary is `target\release\starnet-remote.exe`.

The app binds only to `127.0.0.1` and sends a standard SSDP discovery query on the local network. It does not scan address ranges or send receiver commands. Bluetooth discovery and command support are not implemented yet, and the remote buttons remain disabled until the receiver's actual control protocol is identified. Finding a device by SSDP is not proof that it is the receiver.

## Next protocol details needed

The 2080 Pro Max's remote-control protocol is not established by this initial discovery app. To enable key presses, we will need receiver-specific details such as its network/Bluetooth control service, a compatible phone app and how it connects, or protocol documentation. A photo or sketch of the original remote can help match the button layout, but cannot identify the command protocol by itself.
