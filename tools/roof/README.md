# Convertible roof conversion

Workshop imports the matching `.ycd` and converts it during normal vehicle preparation. No extra software or manual edits are required. The package contains `addon/va_<installed-model>.zcd` and a `roof = convertible` entry. The installer registers the dictionary and the `roof` clip on that vehicle. The clip controls animated window joints directly. The separate list of affected windows stays empty because adding stock hardtop lists to multiple imports can crash the game during startup.

The Rust converter supports a single full-length skeletal animation with rotation and translation tracks, unit-scale joints, compatible parents and a dictionary that fits one 64 KiB streaming page. Invalid or unsupported animations leave a diagnostic in `rvr-roof.txt`. Cars without a matching animation keep their existing behavior.

Some mods use the roof control for a sunroof or hood ornament. Workshop enables the clip's rotation and translation channels on the corresponding joints in all three detail levels. If an older conversion shows the control but the panel stays still, rebuild that car from its original files.

To check several animated cars together, wait for free roam, start each engine and cycle **Convertible Top** in both directions. Check the moving part itself. The game can report an open roof even when the joint ignores translation.

## Independent reference tool

This offline tool turns one extracted GTA V YCD clip into a loose GTA VI ZCD for a specific Workshop conversion. It does not install files, change the game or register a roof controller.

Requirements include Python 3, .NET 10, a built OpenSix.Core.dll, and the VISE stream-anim scripts. By default the tool looks in a sibling OpenSix checkout and work/vise-sdk. Set the OpenSixCore environment variable to override the assembly path and use --vise to select a different SDK checkout.

From the repository root, for the C8 test data under work/roof, run

    python tools/roof/convert.py work/roof/va_c8c.ycd work/roof/imports/c8c/c8c_hi.yft work/roof/prepared/c8c_gta5/rust-ready/addon/c8c_gta5.zft work/roof/output

Use the dictionary and clip named by animConvRoofDictName and animConvRoofName in vehicles.meta. The clip name defaults to roof. Use a trusted mod and the matching converted body. The reference tool expects a full-length clip at its original speed.

The converter maps source tags through YFT joint names to ZFT joint hashes. It corrects for the converted bind pose and keeps native vehicle root space. The output folder receives a sampled .vanim.json and a .zcd after validation. Reusing the same output directory replaces the files with the same names.

VISE checks the dictionary structure. OpenSix reads back each frame to check the timing, clip identity, tracks, local transforms and model-space joint positions. The limits are 1 mm and 0.1 degrees.

## Test in Bay 01

Import and install the C8 convertible in Workshop, build the converter and run the private test from the repository root.

    cargo build --release -p rageconv
    .\tools\showroom\launch.ps1 -RoofDemo -Day

The demo stages the installed package unchanged in the private booth. It seats the player, issues the native lower and raise commands and checks the roof state and hinge position. It saves five photos and a trace under the printed output path. The stripped booth skips story UI, so check the radio wheel separately in free roam.

Keep generated files and source assets local under work/.
