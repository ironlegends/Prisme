# PawnIO cooling modules

Prisme 0.8.2 embeds the unmodified `IntelMSR.bin` and `LpcIO.bin` files from [PawnIO.Modules 0.2.11](https://github.com/namazso/PawnIO.Modules/releases/tag/0.2.11). The module programs are licensed under [LGPL 2.1 or later](COPYING). This folder includes both programs and every header they include, unchanged from [the tagged source](https://github.com/namazso/PawnIO.Modules/tree/52a7e536dff3e53c96917a28caac5e0fa6510696). The headers carry their own 0BSD notices.

| File | SHA-256 |
| --- | --- |
| `release_0_2_11.zip` | `43608cb89bc84247fef1368a139013f7d043e17db6d6c8dfc9b46bf0905a81f4` |
| `IntelMSR.bin` | `d6ed85d65ab17a22f813ef98207d6d537155ee2ded5976a21cb48413c9b92e5f` |
| `LpcIO.bin` | `b3896a1cab0d808fca31fe2ebcae045d59dac690da87b17c858bb8da357eb45e` |

## Build the Windows application

Download the upstream release ZIP and check it with `Get-FileHash`. Extract the two modules to a new local directory. Check both module hashes against this table. Stop on a mismatch. Set `PRISME_COOLING_DIR` to the directory containing the two files and use the [complete application build instructions](../../docs/BUILD.md#windows-zip). A fresh target directory ensures the new application includes those inputs.

## Build or modify the modules

The [upstream workflow](https://github.com/namazso/PawnIO.Modules/blob/52a7e536dff3e53c96917a28caac5e0fa6510696/.github/workflows/ci.yml) uses Pawn 4.1.7152 on Linux. The [upstream toolchain directory](https://github.com/namazso/PawnIO.Modules/tree/52a7e536dff3e53c96917a28caac5e0fa6510696/_pawn) contains both the source RPM and the x86-64 compiler RPM for Enterprise Linux 9. With that compiler installed, run these commands from this folder.

```sh
pawncc IntelMSR.p '-iinclude' '-C64' '-;+' '-(+' '-p'
pawncc LpcIO.p '-iinclude' '-C64' '-;+' '-(+' '-p'
```

The compiler produces `.amx` bytecode. This step does not reproduce the upstream signature. For an offline rebuild with modified inputs, Prisme embeds the bytes supplied as `IntelMSR.bin` and `LpcIO.bin` at compile time. Use the matching application source archive, a separate input directory and a clean build. Rebuild the first-run guide against the changed executable. A successful build does not establish that the [driver](https://pawnio.eu/) will accept a modified module. Keep driver signature checks enabled.

The driver and the optional RAM lighting module `SmbusI801.bin` are separate downloads. Neither is required for the build, preview or simulation. Keep the controller off until independently qualified for the hardware.
