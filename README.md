# Skysum

[![Downloads](https://img.shields.io/github/downloads/zoranmod/SkySum/total?label=downloads)](https://github.com/zoranmod/SkySum/releases)

A small Windows tray calculator written in Rust. Type a calculation, float the answer on your desktop, and start another one. Click a floating number to bring it back into a calculation.

[Download for Windows x64](https://github.com/zoranmod/SkySum/releases/latest/download/Skysum-windows-x64.zip) · [Releases and checksums](https://github.com/zoranmod/SkySum/releases) · [Watch the earlier demo](Skysum-motion.mp4)

![Skysum with one calculator and two floating results. Hovering over a number reveals Copy and Close.](Skysum.png)

## Get started

1. Extract **Skysum.exe** to a folder you want to keep. The Windows x64 build is portable and has no Windows Authenticode certificate.
2. Run it and look for **∑** by the clock. Click to show or hide the main calculator. Right-click for the menu. If Windows puts the icon in the overflow, drag it next to the clock.
3. Type **840 + 375,5** and press **Ctrl+P**. A small floating result appears. Try **24 × 68**, then press **Ctrl+P** again.
4. To add the two results, click the first number, press **+**, click the second number and press **Enter**. The result is **2.847,5**.

Drag a result by its number. Hover to reveal Copy and the red Close button. Use **Ctrl+N**, Shift-click ∑ or run the executable again for another calculator. A hidden main window reopens first. Drag a calculator by the ∑ icon or the empty space in its title bar.

Drag any corner to resize a calculator proportionally from 80% to 180%, within the available screen area. Skysum remembers the last size for new windows and your next launch. The tray menu and floating results keep their own sizes.

## Link results

While typing, you see the full expression and the current entry. Press **Enter** or **=** to see the total. Floating a result with **Ctrl+P** also confirms it.

1. Open additional calculators with **Ctrl+N**. Press **F2** to name each window. Confirm amounts with **Enter** or **=**.
2. Press **Ctrl+L** or click the chain icon. Select source rows or choose **All** for all open calculators with confirmed amounts. Page through longer lists with the arrows or mouse wheel.
3. Click the sign beside each amount to add or subtract it. With two sources you can also multiply, divide or swap the order.
4. Select **Pill** or **Calculator**. Confirm a change in any source to refresh the total.

![Choosing four sources for a linked result](Skysum-Links.png)

Hover over a linked pill to reveal its connections. Click a sign on a curve to switch between addition and subtraction. The curves let clicks pass through. When space is tight, use the chain icon to edit every sign. The lines disappear after you move away. Windows reduced motion disables the travelling pulse.

To extend a sum, drag another confirmed amount onto the pill, or hover over the pill and click **+**. The new calculator joins on its first confirmation. For a separate group, start from a source calculator and choose another set of amounts.

Closing a source or encountering an invalid combination freezes the last valid result. Editing the output calculator detaches it. A group uses independent calculators as sources. Names and links last for the session and do not convert currencies.

## Updates

Right-click **∑** and choose **Settings**, or press **Ctrl+,** inside a calculator. Use **Check for updates** at any time. By default Skysum checks GitHub for the latest stable release once every 24 hours while running. Switch off **Check daily for updates** for manual checks only. Available versions appear in Settings and the tray menu.

Read the highlights and choose **Later** or **Update**. Updating closes all Skysum windows, including floating results and unfinished calculations. Saved history and settings remain. Use a writable folder. Skysum verifies a detached Ed25519 signature covering the version and executable digest before replacement. It keeps the previous executable until the new tray starts and attempts to restore it if startup fails.

Versions through 0.6.0 require a manual upgrade. Quit Skysum, extract the ZIP and replace the old executable.

## Keyboard and history

| Action | Shortcut |
| --- | --- |
| Confirm the calculation | Enter or = |
| Copy the result | Ctrl+C or click the amount |
| Copy the calculation | Ctrl+Shift+C |
| Paste a number or calculation | Ctrl+V |
| Undo or redo | Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z |
| Remove the last character | Backspace |
| Clear the line | Delete or C |
| Review a long calculation | Left, Right, Home, End or the mouse wheel |
| Float a result | Ctrl+P |
| Open another calculator | Ctrl+N |
| Show shortcuts | F1 |
| Move between controls | Tab or Shift+Tab |
| Use the selected control | Space or Enter |
| Go back or close the panel | Esc |

Open **History** with the list and clock icon. All calculator windows share up to 500 confirmed calculations across restarts. Press **Enter**, **=** or float a result to save it. Repeating the same expression on the same local day updates its time.

- Select **Newest first** or **Oldest first** to change the order. Skysum remembers your choice.
- Use the wheel, the footer arrows, Page Up, Page Down, Home or End to browse by date.
- Click a row to bring back the full expression. Use the copy icon beside it to copy just the number and stay in History.
- **Clear all** asks for confirmation, then removes the history file. **Undo clear** is available for six seconds, until you save a new calculation or quit. It does not clear the current displays, floating results, clipboard or the separate 32-step editing history of each open calculator.

Closing the main window hides it. Floating results stay until you close them or quit Skysum.

### Numbers

- Use a comma or period for the decimal point. Results display a decimal comma and periods between thousands. Copied numbers omit the thousands separators.
- Paste expressions such as **1.234,50 × 2**, **1,234.50 / 2** or **1 234,50 + 10%**. A single comma or period always means a decimal separator. Pasting after an operator treats a compound expression as one operand. Invalid pastes leave your calculation intact.
- Multiplication and division take precedence. Use parentheses to group terms. Enter closes any open groups. With addition or subtraction, the percentage applies to the subtotal. **200 + 10%** gives **220**, and **200 × 10%** gives **20**.
- Enter up to 15 integer digits and nine decimal places per number. Skysum uses checked fixed-point arithmetic with nine extra decimal places during calculation. Results round to nine places. The input limit is 128 characters after normalization and 16 nested groups.

## Appearance and local data

Choose System, Light, Dark or OLED. Move **Transparency** to adjust all calculators and floating results together. Set it to zero for a solid background. Monochrome keeps the red Close button on results. Skysum follows the Windows animation preference.

[See the themes](Skysum-Themes.png) · [History and shortcuts](Skysum-Keys.png)

Skysum stores confirmed expressions and timestamps in **%LOCALAPPDATA%\Skysum\history.dat**, protected with Windows Data Protection for the current user. It recalculates the results when it opens the file. If the existing file cannot be read, Skysum leaves it intact until you explicitly clear it. Use **Clear all** before removing the app if you want to remove the saved history too.

Skysum accesses the clipboard on explicit copy or paste. When glass is enabled, the app samples the area under a window on opening, after a move or after a display change, keeps a small blurred version in memory and uses live transparency between samples. It never streams or saves desktop captures. Skysum has no telemetry. Update checks request public release metadata from GitHub. Only choosing Update downloads the signature and executable. Calculations, clipboard contents, settings and desktop samples stay local.

Preferences are stored under **HKCU\Software\Skysum**. The optional **Start with Windows** switch creates a per-user Run entry that launches the executable with **--tray**. Turn it off before moving or deleting the executable. To exit completely, right-click ∑ and choose **Quit Skysum**.

## Build

Use stable Rust with the x86-64 MSVC toolchain, Visual Studio C++ Build Tools and a Windows SDK. The application icon and both tray icons are included.

```powershell
cargo test --release --locked --all-features
cargo clippy --release --locked --all-targets --all-features -- -D warnings
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release --locked
```

The release build links the C runtime statically. The executable is **target\release\Skysum.exe**. **--smoke** uses a separate window class to test the tray, linking, history and floating results, then exits. The optional **film** feature adds **--stills** and **--film** for synthetic rendering tests. Run those in an empty folder. To regenerate the icon resources, run **python design/make_icons.py** with Pillow installed.
