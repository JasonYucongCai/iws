# Dear ImGui on Windows 11: Setup, Backends, Dependencies, Licensing, and Reuse

## 1. Overview

Dear ImGui (often called ImGui) is a lightweight, immediate-mode GUI
library written in C++. It provides user-interface elements such as
windows, buttons, menus, checkboxes, sliders, input fields, and tables.

Dear ImGui is **not a complete standalone desktop application
framework**. A typical application combines:

-   **Dear ImGui** for creating the user interface.
-   A **platform/window backend** for creating a window and receiving
    keyboard, mouse, and other input.
-   A **renderer backend** for drawing the ImGui interface.
-   A graphics API and the relevant operating-system graphics driver.

The good news is that the Dear ImGui repository already contains several
platform and renderer backend implementations. You normally do not need
to write those integrations yourself.

This guide focuses on Windows 11, Visual Studio 2022, C++, and the
common choices GLFW + OpenGL3, SDL3 + OpenGL3, and native Win32 +
DirectX 11.

------------------------------------------------------------------------

## 2. What cloning the Dear ImGui repository gives you

Cloning the official repository downloads the source code. It does not
install a compiler, IDE, windowing library, or graphics driver.

A typical repository layout looks like this:

``` text
imgui/
├── imconfig.h
├── imgui.cpp
├── imgui.h
├── imgui_demo.cpp
├── imgui_draw.cpp
├── imgui_tables.cpp
├── imgui_widgets.cpp
├── imstb_rectpack.h
├── imstb_textedit.h
├── imstb_truetype.h
├── backends/
│   ├── imgui_impl_glfw.cpp
│   ├── imgui_impl_glfw.h
│   ├── imgui_impl_sdl3.cpp
│   ├── imgui_impl_sdl3.h
│   ├── imgui_impl_win32.cpp
│   ├── imgui_impl_win32.h
│   ├── imgui_impl_opengl3.cpp
│   ├── imgui_impl_opengl3.h
│   ├── imgui_impl_dx11.cpp
│   └── imgui_impl_dx11.h
├── examples/
├── docs/
└── misc/
```

The exact contents can change between Dear ImGui versions. Check your
cloned repository rather than assuming every backend or example is
present.

### Important core files

  File                  Purpose
  --------------------- -----------------------------------------
  `imgui.cpp`           Main Dear ImGui implementation
  `imgui.h`             Public API
  `imgui_draw.cpp`      Draw-list and rendering data generation
  `imgui_widgets.cpp`   Standard widgets
  `imgui_tables.cpp`    Tables
  `imgui_demo.cpp`      Optional interactive demonstration code
  `backends/`           Platform and renderer integrations

Dear ImGui's source files are normally compiled directly into your
application, or built as a library and linked to it.

------------------------------------------------------------------------

## 3. What you need to install on Windows 11

For a typical Visual Studio C++ workflow, install:

1.  **Visual Studio 2022 Community** (or another suitable Visual Studio
    edition).
2.  The **Desktop development with C++** workload.
3.  An MSVC C++ compiler toolset.
4.  A Windows SDK.
5.  CMake, if you choose a CMake-based build.

Official downloads:

-   Visual Studio: <https://visualstudio.microsoft.com/vs/community/>
-   CMake: <https://cmake.org/download/>

In Visual Studio Installer, select **Desktop development with C++**.
Make sure an MSVC toolset and a Windows 10 or Windows 11 SDK are
selected.

### Do I have to install OpenGL 3?

Usually, no separate OpenGL SDK installation is required just to run an
OpenGL application on Windows.

OpenGL is a graphics API. The implementation and supported OpenGL
version are provided by the graphics driver. Keep your GPU driver up to
date and check that your hardware and driver support the OpenGL version
your application requests.

For example, requesting an OpenGL 3.3 Core context requires a graphics
driver that supports it.

### Do I have to install GLFW or SDL?

If you choose GLFW, you need to make GLFW available to your project,
usually by downloading/building it or using a package manager such as
vcpkg.

If you choose SDL3, you need to make SDL3 available to your project in
the same way.

You do not need both. They are alternative platform/window and input
libraries for this kind of setup.

### Do I have to install GLAD?

Not necessarily. When using Dear ImGui's standard OpenGL3 renderer
backend, it includes its own OpenGL function loader. In that
configuration, a separate GLAD dependency is generally unnecessary.

If you write your own OpenGL rendering code, you may choose GLAD or
another OpenGL function loader. Check the version of the Dear ImGui
backend you are using and its source files.

------------------------------------------------------------------------

## 4. Understanding the components

### Dear ImGui

Dear ImGui creates the GUI: windows, buttons, text, menus, sliders,
tables, and so on.

It does not independently create a native desktop window or directly
manage the operating system's input events. It needs a platform backend
and a renderer backend.

### GLFW

GLFW is a lightweight, cross-platform library for creating windows and
OpenGL/Vulkan contexts and handling input.

It provides functionality such as:

-   Creating and managing an application window.
-   Creating an OpenGL context.
-   Keyboard and mouse input.
-   Window resize and close events.
-   Joystick and gamepad input support.

GLFW is a good fit for small desktop tools, visualizers, editors, and
applications that need a window and input without a large multimedia
framework.

Official site: <https://www.glfw.org/>

### SDL3

SDL (Simple DirectMedia Layer) is a cross-platform multimedia and
platform library. SDL3 can provide:

-   Window management.
-   Keyboard and mouse input.
-   Game controller support.
-   Audio facilities.
-   Other multimedia and platform functionality.

SDL3 is often a good fit for games and applications that need more than
basic window and input management.

Official project: <https://github.com/libsdl-org/SDL>

**Note:** SDL2 and SDL3 are different major versions. Dear ImGui has
separate backend integrations for them. Use the backend matching the SDL
version you actually link.

### OpenGL

OpenGL is a graphics API used to render graphics through a GPU. It is
not a windowing library and it is not something you normally install as
a separate Windows application.

The OpenGL context is created through a platform/window system such as
GLFW, SDL, or native Windows APIs. The graphics driver implements the
OpenGL functionality.

### GLAD

GLAD is an OpenGL function loader generator. Modern OpenGL functions are
commonly obtained dynamically after an OpenGL context has been created.
GLAD can generate code to load those function pointers.

GLAD is useful when you write your own OpenGL renderer. However, Dear
ImGui's OpenGL3 backend normally brings its own loader, so you usually
do not need a separate GLAD dependency just to use that backend.

------------------------------------------------------------------------

## 5. GLFW + OpenGL3 versus SDL3 + OpenGL3

Both combinations work with Dear ImGui. The key difference is the
platform layer.

  -----------------------------------------------------------------------
  Feature                 GLFW + OpenGL3          SDL3 + OpenGL3
  ----------------------- ----------------------- -----------------------
  Window creation         Yes                     Yes

  Keyboard and mouse      Yes                     Yes

  OpenGL context creation Yes                     Yes

  Game controllers        Basic joystick/gamepad  Broad controller
                          support                 support

  Audio framework         No                      Yes

  Multimedia facilities   Limited                 Extensive

  Typical scope           Window/input/context    Broader
                                                  multimedia/platform
                                                  layer

  Learning curve for a    Often simpler           Broader API surface
  small GUI                                       
  -----------------------------------------------------------------------

### Choose GLFW when

-   You are making a desktop utility or GUI tool.
-   You need a window, keyboard, mouse, and an OpenGL context.
-   You want a relatively small platform dependency.
-   You do not need SDL's audio and multimedia facilities.

### Choose SDL3 when

-   You are developing a game or multimedia application.
-   You need audio, controller support, and broader platform services.
-   You want one framework to manage more of the application platform
    layer.

For a straightforward Dear ImGui desktop utility, GLFW is a simple
starting point. For a game or multimedia application, SDL3 may be a
better fit.

------------------------------------------------------------------------

## 6. Dear ImGui already includes backend integrations

The repository contains backend source files. Common examples include:

``` text
imgui/backends/
├── imgui_impl_glfw.cpp
├── imgui_impl_glfw.h
├── imgui_impl_sdl3.cpp
├── imgui_impl_sdl3.h
├── imgui_impl_win32.cpp
├── imgui_impl_win32.h
├── imgui_impl_opengl3.cpp
├── imgui_impl_opengl3.h
├── imgui_impl_dx11.cpp
└── imgui_impl_dx11.h
```

The backend files are integrations; they do not mean that Dear ImGui
includes GLFW or SDL themselves.

### Common backend combinations

  -----------------------------------------------------------------------
  Platform backend        Renderer backend        What it uses
  ----------------------- ----------------------- -----------------------
  `imgui_impl_glfw`       `imgui_impl_opengl3`    GLFW + OpenGL

  `imgui_impl_sdl3`       `imgui_impl_opengl3`    SDL3 + OpenGL

  `imgui_impl_win32`      `imgui_impl_dx11`       Native Win32 + DirectX
                                                  11

  `imgui_impl_win32`      `imgui_impl_opengl3`    Native Win32 + OpenGL,
                                                  with context management
                                                  supplied by your code
  -----------------------------------------------------------------------

### Can I skip both GLFW and SDL?

Yes, if you use another platform/window system.

On Windows, Dear ImGui has a Win32 platform backend. You can use it with
a renderer backend such as DirectX 11, or with OpenGL if you create and
manage the OpenGL context yourself using Windows APIs.

For a native Windows application, **Win32 + DirectX 11 + Dear ImGui** is
a practical choice. It avoids GLFW and SDL. It uses the Windows SDK and
DirectX headers/libraries available through the Windows development
environment.

For a beginner who wants OpenGL, GLFW + OpenGL3 is usually easier than
implementing native Win32 window and OpenGL context management manually.

------------------------------------------------------------------------

## 7. A simple example of using Dear ImGui widgets

A function that creates a GUI window might look like this:

``` cpp
#include "imgui.h"

void DrawMyGUI()
{
    ImGui::Begin("My First Window");

    ImGui::Text("Hello, Dear ImGui!");

    static int counter = 0;

    if (ImGui::Button("Click Me"))
    {
        counter++;
    }

    ImGui::Text("Button clicked: %d times", counter);

    ImGui::End();
}
```

This function must be called every frame during the ImGui frame-building
phase: after the relevant `NewFrame()` calls and before
`ImGui::Render()`.

Some common widgets:

``` cpp
ImGui::Text("Hello!");

ImGui::Button("Click");

ImGui::Checkbox("Enable feature", &enabled);

ImGui::SliderFloat("Speed", &speed, 0.0f, 100.0f);

ImGui::InputInt("Value", &value);

ImGui::ColorEdit3("Color", color);

ImGui::Separator();
```

The `imgui_demo.cpp` file contains a large interactive demonstration of
widgets and features. It is optional to compile, but useful while
learning.

------------------------------------------------------------------------

## 8. Basic application lifecycle

A typical Dear ImGui application follows this pattern:

1.  Initialize the platform library (GLFW, SDL, or native Win32).
2.  Create a window and graphics context.
3.  Initialize the renderer/platform backend(s).
4.  Create the Dear ImGui context.
5.  Each frame:
    -   Start a new renderer backend frame.
    -   Start a new platform backend frame.
    -   Call `ImGui::NewFrame()`.
    -   Build your interface with ImGui calls.
    -   Call `ImGui::Render()`.
    -   Render the ImGui draw data using the renderer backend.
    -   Present/swap the frame.
6.  On exit, shut down the backends and destroy the ImGui context,
    graphics context, and window.

The exact initialization order and function calls depend on the selected
example/backend and the Dear ImGui version. Use the matching official
example in your cloned repository as the implementation reference.

------------------------------------------------------------------------

## 9. Licensing and Apache License 2.0 compatibility

The common licenses for these components are permissive and are
generally compatible with using them in an Apache-2.0-licensed project.

  -----------------------------------------------------------------------
  Component               Common license          Generally compatible
                                                  with Apache-2.0
                                                  project?
  ----------------------- ----------------------- -----------------------
  Dear ImGui              MIT                     Yes

  GLFW                    zlib/libpng             Yes

  SDL3                    zlib                    Yes

  GLAD                    Depends on generated    Check the license
                          version/configuration   included with your
                                                  generated files

  OpenGL                  Khronos                 Check the terms
                          API/specification and   relevant to any
                          driver ecosystem        redistributed
                                                  implementation or SDK
                                                  components
  -----------------------------------------------------------------------

### What does compatibility mean?

You can generally:

-   Use these libraries in commercial software.
-   Distribute applications that use them.
-   Keep your own application source code private, if you choose.
-   License your own application code under Apache License 2.0.
-   Modify permissively licensed dependencies, subject to their license
    conditions.

However, do not claim that you own the third-party libraries or replace
their original licenses with Apache 2.0. Preserve the applicable
copyright and license notices when redistributing the libraries or their
source.

### Example project layout

``` text
MyApplication/
├── LICENSE                         # Your project: Apache-2.0
├── THIRD_PARTY_NOTICES.md
├── src/
│   └── main.cpp
├── third_party/
│   ├── imgui/
│   │   └── LICENSE.txt             # Preserve upstream MIT notice
│   ├── glfw/
│   │   └── LICENSE.md              # Preserve upstream license
│   └── ...
└── assets/
```

Check the exact license files in the versions you download. Also check
licenses for fonts, icons, image assets, generated loader files, and
every other dependency. A library's license does not automatically cover
its optional assets or dependencies.

This is a general compatibility overview, not formal legal advice.

### Official licensing references

-   Dear ImGui: <https://github.com/ocornut/imgui>
-   GLFW: <https://www.glfw.org/license.html>
-   SDL: <https://github.com/libsdl-org/SDL>
-   Apache License 2.0: <https://www.apache.org/licenses/LICENSE-2.0>

------------------------------------------------------------------------

## 10. Sharing one Dear ImGui folder across multiple projects

You do **not** need a separate copy of Dear ImGui for every application.
Multiple projects can reference the same checkout.

A possible directory structure:

``` text
C:/Development/
├── Libraries/
│   └── imgui/                 # One shared Dear ImGui checkout
│       ├── imgui.cpp
│       ├── imgui.h
│       └── backends/
├── ProjectA/
│   ├── CMakeLists.txt
│   └── src/
├── ProjectB/
│   ├── CMakeLists.txt
│   └── src/
└── ProjectC/
    ├── CMakeLists.txt
    └── src/
```

### Visual Studio include paths

For each project, add the shared ImGui directories to:

**Project Properties → C/C++ → General → Additional Include
Directories**

For example:

``` text
C:\Development\Libraries\imgui
C:\Development\Libraries\imgui\backends
```

### Compile the ImGui source files

For a typical build, compile these core files into each separate
application:

``` text
imgui.cpp
imgui_draw.cpp
imgui_widgets.cpp
imgui_tables.cpp
```

`imgui_demo.cpp` is optional.

Then compile the backend source files that match your selected platform
and renderer. For example:

**GLFW + OpenGL3**

``` text
backends/imgui_impl_glfw.cpp
backends/imgui_impl_opengl3.cpp
```

**SDL3 + OpenGL3**

``` text
backends/imgui_impl_sdl3.cpp
backends/imgui_impl_opengl3.cpp
```

**Win32 + DirectX 11**

``` text
backends/imgui_impl_win32.cpp
backends/imgui_impl_dx11.cpp
```

Your project must also link the selected external library (GLFW or
SDL3), as well as any required system libraries.

### Important distinction

It is fine for Project A and Project B to each compile their own copy of
the ImGui source files into their separate executables.

Do not compile the same ImGui implementation source files more than once
into the same executable. For example, if you build ImGui as a static
library and link it, do not also compile those same implementation
`.cpp` files directly into the application.

### Updating the shared repository

You can update the shared checkout with Git:

``` powershell
cd C:\Development\Libraries\imgui
git pull
```

All projects referencing that folder will see the updated source on
their next build.

Be aware that a new Dear ImGui version can introduce API or behavior
changes. Test all dependent projects after updating, and consider
pinning a known-good commit or release for projects that need
reproducible builds.

------------------------------------------------------------------------

## 11. CMake and managing dependencies

For several projects, CMake can make shared dependencies easier to
manage than manually maintaining Visual Studio project settings.

You can organize a project so that it references the shared Dear ImGui
directory and builds the required source files. GLFW or SDL3 can be
provided through a package manager such as vcpkg, or built and
configured as part of your CMake setup.

Useful resources:

-   Dear ImGui repository and examples:
    <https://github.com/ocornut/imgui>
-   GLFW documentation: <https://www.glfw.org/docs/latest/>
-   SDL documentation: <https://wiki.libsdl.org/SDL3/FrontPage>
-   CMake: <https://cmake.org/>
-   vcpkg: <https://vcpkg.io/>

The exact CMake configuration depends on the selected backend and how
you obtain GLFW or SDL3. Start from the example directory in the version
of Dear ImGui you cloned; example availability and build instructions
can change between versions.

------------------------------------------------------------------------

## 12. Practical recommendations

### If your goal is a small Windows desktop GUI tool

A straightforward cross-platform setup is:

-   Windows 11
-   Visual Studio 2022
-   C++17 or newer
-   Dear ImGui
-   GLFW 3
-   OpenGL 3.3 Core
-   Dear ImGui's GLFW and OpenGL3 backends
-   CMake (recommended)

You generally do not need a separate GLAD dependency when using Dear
ImGui's standard OpenGL3 backend.

### If your goal is a game or multimedia application

Consider:

-   Dear ImGui
-   SDL3
-   OpenGL3 (or another renderer)
-   Dear ImGui's SDL3 and renderer backends

SDL3 provides more multimedia and platform functionality than GLFW.

### If your goal is a native Windows-only desktop application

Consider:

-   Dear ImGui
-   Win32 platform backend
-   DirectX 11 renderer backend

This avoids GLFW and SDL. You do not need to install OpenGL for this
configuration.

------------------------------------------------------------------------

## 13. Quick answers

**Does cloning Dear ImGui mean everything is installed?**\
No. Cloning gives you the source. You still need a C++ build environment
and the external dependencies for your chosen backend.

**Do I install OpenGL 3 separately?**\
Usually no. OpenGL support is provided by the GPU driver. Make sure the
driver supports the OpenGL version you request.

**Do I need GLAD?**\
Usually not when using Dear ImGui's standard OpenGL3 renderer backend,
which includes its own loader. You may use GLAD for your own OpenGL
code.

**Does Dear ImGui include GLFW or SDL?**\
No. It includes backend integration source files for those libraries,
but you must obtain GLFW or SDL separately if you choose them.

**Can I skip both GLFW and SDL?**\
Yes. Use another platform/window layer, such as native Win32. Dear ImGui
provides a Win32 platform backend. For Win32 + OpenGL, you must
create/manage the OpenGL context yourself; for Win32 + DirectX 11, Dear
ImGui provides a DirectX 11 renderer backend.

**Can I use the same ImGui folder for several projects?**\
Yes. Keep one shared checkout and reference it from each project. Each
separate application builds or links ImGui for itself.

**Are the licenses compatible with Apache 2.0?**\
The MIT and zlib-style licenses used by Dear ImGui, GLFW, and SDL3 are
generally compatible with an Apache-2.0-licensed application. Preserve
each dependency's notices and check every other dependency's license.

------------------------------------------------------------------------

## 14. Suggested first step

For a first working OpenGL-based application on Windows 11:

1.  Install Visual Studio 2022 with Desktop development with C++.
2.  Keep your existing Dear ImGui clone.
3.  Choose either GLFW 3 or SDL3 (not both).
4.  Use the matching Dear ImGui platform backend and the OpenGL3
    renderer backend.
5.  Start with the corresponding example in your cloned repository.
6.  Build and run it before adding your own widgets.

For a small desktop GUI, GLFW + OpenGL3 is a sensible first choice. For
multimedia or game development, consider SDL3 + OpenGL3.
