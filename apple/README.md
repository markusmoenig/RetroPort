# RetroPort on iPad and Apple TV

From the repository root, run `./scripts/fetch-apple-cores.sh ios` for iPad or `./scripts/fetch-apple-cores.sh tvos` for Apple TV. Open [RetroPort.xcodeproj](RetroPort.xcodeproj) and select the **RetroPort** scheme. For a physical device, choose your development team under Signing & Capabilities and select the device as the run destination.

The iPad and Apple TV apps run the shared Rust Discover and Library screens through wgpu and Metal. The device builds bundle the Mac app's catalogue, including Atari 2600, Sega Master System, Mega Drive / Genesis, and Game Gear. For **8 Bit Island**, enter commands using the on-screen field.

The device builds sign the additional Libretro cores as embedded frameworks. The iPad and Apple TV simulators bundle the Game Boy and Game Boy Color catalog.

## Pair an Apple TV with Xcode

The physical build requires tvOS 18 or later.

1. Connect your Mac and Apple TV to the same local network. On the TV, leave **Settings → Remotes and Devices → Remote App and Devices** open.
2. In Xcode, choose **Xcode → Open Developer Tool → Device Hub**. Click **+ → Pair Nearby Device**, select **Apple TV**, and choose your device.
3. Enter the PIN displayed on the TV and accept the trust prompt if it appears. Select the paired Apple TV as the **RetroPort** run destination and press **⌘R**. See [Apple’s Device Hub guide](https://developer.apple.com/documentation/xcode/managing-your-simulated-and-physical-devices-in-device-hub).

Use the Siri Remote to browse and a paired extended gamepad for gameplay. Press **Back** on the remote to return to the library and save. Apple TV stores save states in its local cache, which the system can reclaim when storage runs low.

## Rust targets

The Xcode build phase builds and links the Rust static library. Install the target for the destination you want to build.

| Destination | Rust target |
| --- | --- |
| iPad | `aarch64-apple-ios` |
| iPad Simulator on Apple Silicon | `aarch64-apple-ios-sim` |
| Apple TV | `aarch64-apple-tvos` |
| Apple TV Simulator on Apple Silicon | `aarch64-apple-tvos-sim` |

The shared emulator and renderer are in [emulation](../emulation/src/lib.rs) and [rendering](../rendering/src/lib.rs). The Swift shell owns the Metal layer, touch and game controller events, audio output, and application lifecycle.
