# macOS: the `fc://` link type

`Info.plist` declares the `fc` scheme (`CFBundleURLTypes`). Put it in `Modde.app/Contents/` next to
`MacOS/frankencanvas`; Launch Services then offers the bundle for every `fc://` link, and `open fc://board/3` finds it.

**What is done:** the second-launch handover (`fc_net::link_socket`, a Unix socket in the project folder) compiles
for macOS, and `frankencanvas --activate-link fc://board/3` hands the link to the running window the same way as on
Linux.

**What is not:** macOS does not pass the link to the program on its command line. It sends an Apple Event
(`application:openURLs:`), which winit 0.30 (the version eframe uses) does not forward, so a click on an `fc://`
link starts or raises the app without telling it which link. Until winit exposes it, the bundle needs a small
launcher that reads the event and runs `frankencanvas --activate-link <link>`, or an eframe/winit upgrade.

Nothing here was run: the build machines are Linux.
