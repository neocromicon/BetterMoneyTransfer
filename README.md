# BetterMoneyTransfer

**Enter exact ATM amounts with your keyboard or controller.**

BetterMoneyTransfer is a lightweight quality-of-life mod
for GTA VI single-player that improves the original ATM
deposit and withdrawal menus.

Instead of holding the left or right button and waiting
for the amount to increase or decrease, simply type
the amount you want.

Controller players can use a dedicated on-screen keypad.


## Screenshots

### Controller keypad

![Controller keypad](screenshots/controller-keypad.png)

### Startup notification

![Startup notification](screenshots/startup-notification.png)

## Features

- Direct numeric keyboard input
- Numpad support
- Controller-friendly on-screen keypad
- Backspace to remove the last digit
- Instant minimum and maximum amount selection
- Automatic ATM detection
- Context-sensitive input handling
- Startup notification
- Original transaction logic and balance limits
- No additional game assets required

This is not a money cheat. The mod does not create money,
modify account balances directly or bypass the game's
transaction limits.

## Requirements

- Windows x64
- GTA VI Xbox Series build 1.0.2.1 (1794606036)
- Compatible LarpCity installation
- ViceHook 0.3.2

Tested with LarpCity v1.3.1-rc.1.

Other builds and compatibility layers are not currently
verified.

ViceHook:
https://github.com/0x000NULL/vicehook

## Installation

1. Close the game.
2. Install ViceHook if it is not already installed.
3. Extract BetterMoneyTransfer.dll into your mods folder.
4. Launch the game normally.

A notification will confirm successful initialization:

    BetterMoneyTransfer 0.2.2 ready

No additional configuration is required.

## Keyboard controls

Open an ATM, select Deposit or Withdraw and focus
the amount selector.

| Key | Action |
| --- | --- |
| 0-9 | Enter amount |
| Numpad 0-9 | Enter amount |
| Backspace | Delete last digit |
| Delete | Reset amount |
| Home | Select minimum |
| End | Select maximum |
| Left / Right | Original amount adjustment |

The game's normal confirmation and cancellation controls
remain unchanged.

The selected amount is automatically limited by the
available balance and the game's original minimum
and maximum values.

## Controller controls

With the ATM amount selector focused:

| Button | Action |
| --- | --- |
| Y | Open keypad |
| D-Pad | Navigate |
| A | Select |
| B | Close keypad |

The keypad provides digits 0-9, MIN, MAX, DEL, RESET
and OK.

OK closes the keypad without performing a transaction.
You must confirm the transaction using the original
ATM menu.

The keypad closes automatically when the game loses focus.

Controller support has been tested with XInput.

## Compatibility

Successfully tested alongside:

- ViceHook 0.3.2
- Kerosene
- Larp Phone Web Mod

Compatibility with all other plugins is not guaranteed.

Do not trace or independently hook the same native
handlers while BetterMoneyTransfer is active.

Restart the game after installing, updating or removing
the mod. Hot reloading is not supported.

## Troubleshooting

If the startup notification does not appear, check:

    mods/BetterMoneyTransfer.log

The mod checks the supported game build before
installing its native hooks.

If you encounter problems, report your game build,
compatibility layer version, ViceHook version and
relevant log entries.

## Building from source

Requirements:

- Git
- Rust with the x86_64-pc-windows-msvc target
- Visual Studio 2022 Build Tools with C++ support
- Windows SDK
- CMake 3.21 or newer

Run from the repository directory:

    powershell -ExecutionPolicy Bypass -File .\build.ps1

The resulting DLL is placed in:

    dist/BetterMoneyTransfer.dll

The build script downloads the pinned MinHook source
and compiles it as a static library.

No game files or local research files are required
to compile this project.

## Current limitations

- ATM deposits and withdrawals only.
- Cash stash menus are not supported yet.
- Only the specified game build has been verified.
- Controller input requires a compatible XInput device.
- Conflicts with other native hooks are possible.

## Credits

Developed by neocromicon.

Thanks to the developers of:

- [ViceHook](https://github.com/0x000NULL/vicehook)
- [MinHook](https://github.com/TsudaKageyu/minhook)
- [ScriptHook VI](https://github.com/modpapi/scripthook-vi)
  and its NativeDB contributors.

Native identification and signature information used
during development is based in part on the GTA VI
NativeDB, distributed under CC BY 4.0.

See the licenses directory for third-party notices.

## License

BetterMoneyTransfer's own source code is licensed
under the MIT License.

Third-party components retain their respective licenses.

This project is unofficial and is not affiliated with
Rockstar Games, Take-Two Interactive or the developers
of the supported compatibility layers.

No original game files are included.