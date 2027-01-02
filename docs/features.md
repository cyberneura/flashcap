# What Flashcap can do

Flashcap is a screenshot and annotation app for macOS and Windows. Take a screenshot, point at things, hide what
must not be shared, and drag the result into Slack or another app. This page shows what you can do with it.

![Drawing a box, numbered steps and an arrow on a screenshot, then hiding the email, API key and IP address with one click](images/demo.gif)

- [Point at things with boxes, text and arrows that bend](#point-at-things-with-boxes-text-and-arrows-that-bend)
- [Number the steps](#number-the-steps)
- [Make one part stand out with a spotlight or a highlighter](#make-one-part-stand-out-with-a-spotlight-or-a-highlighter)
- [Show a small part bigger with the magnifier](#show-a-small-part-bigger-with-the-magnifier)
- [Hide emails, IP addresses and API keys with one click](#hide-emails-ip-addresses-and-api-keys-with-one-click)
- [Ask Claude Code or Codex to edit the image](#ask-claude-code-or-codex-to-edit-the-image)
- [Pin the image on top of other windows](#pin-the-image-on-top-of-other-windows)
- [Go back to earlier screenshots in the sidebar](#go-back-to-earlier-screenshots-in-the-sidebar)
- [Copy the text on the screen](#copy-the-text-on-the-screen)
- [Drag the result straight into Slack](#drag-the-result-straight-into-slack)
- [Record part of the screen as MP4 or GIF](#record-part-of-the-screen-as-mp4-or-gif)
- [Update from inside the app](#update-from-inside-the-app)

## Point at things with boxes, text and arrows that bend

![A red box around the email field, the text "Then press Save" and an arrow that curves over the Cancel button to the Save button](images/annotate.png)

Draw arrows, lines, rectangles, ellipses and freehand pen lines, and write text. When an arrow would cross
something, drag the handle in its middle to curve it around (the arrowhead follows the curve). Text can have
several lines and a rounded background box, so it stays readable on photos and busy screens. Every shape keeps its
handles: move it, resize it, change its color or thickness, or duplicate it with ⌘D. The arrow keys move the
selected one by a pixel (ten with Shift), to line things up exactly.

Each tool has a single key while an image is open: `A` arrow, `L` line, `P` pen, `R` rectangle, `E` ellipse,
`T` text, and so on.

## Number the steps

![Red numbered markers 1, 2 and 3 next to the Name, Email and API key fields, and 4 on the Save button](images/steps.png)

Click to place numbered markers (1, 2, 3…) for step-by-step instructions. Delete one and the others are numbered
again.

## Make one part stand out with a spotlight or a highlighter

![Everything except the API key and Server IP rows is darker](images/spotlight.png)

The spotlight makes everything outside the box darker (50% by default, 30 to 85% from the toolbar). You can place
several spotlights, and arrows and text stay on top of the dark part. The highlighter puts a yellow see-through
box over a line of text.

## Show a small part bigger with the magnifier

![The small build number at the bottom is shown twice as large in a box next to it, with a line joining them](images/magnify.png)

Drag over a small area (`Z`) and Flashcap places a larger copy of it (1.5x, 2x or 3x) next to it, as a rounded or
round lens with an optional line to the original. If you have hidden something in that area, it stays hidden in the
lens too.

## Give a white screenshot an edge

A screenshot of a white window disappears into a white page. The **Image border** button draws a thin line along the
edge of the whole image, in light gray or any color. The image keeps its size. Preferences can add it to every new
capture.

## Hide emails, IP addresses and API keys with one click

![The name is covered with a mosaic, and the email, API key and IP address are covered with black boxes](images/redact.png)

The mask tool covers an area with mosaic, blur or a solid fill. On macOS, **Redact sensitive text** reads the text
in the image and covers every line that has an email address, an IPv4 address, an API key or token (`sk-`, `ghp_`,
`xoxb-`, `AKIA`…), or a credit card number. These are normal masks: delete one that is not needed, or add one that
was missed. They are always solid fills, because mosaic and blur can sometimes be undone. The text is read on the
Mac, and the image is not sent anywhere.

## Ask Claude Code or Codex to edit the image

![The chat pane on the right: asked to hide the email and API key and point at the Save button, Claude Code covered both with black boxes and drew an arrow](images/ai-chat.png)

Open the chat pane and tell the agent what to change: "blur the faces", "put an arrow on the Save button", "hide
the email addresses". It looks at the image and uses Flashcap's own tools (masks, arrows, shapes, text, steps,
magnifier, crop), so every change can be undone with ⌘Z. You can also ask questions about the image.

Flashcap starts the `claude` or `codex` command already on your Mac and uses its login, so there is no API key to
set. The image is sent to that agent's provider (Anthropic or OpenAI); areas you have masked are not sent. The
agent cannot use anything except Flashcap's tools: its shell, files, web access and MCP servers are turned off for
the chat. It is off by default (Preferences > AI Chat) and works on macOS only. Where the agent puts things is its
own guess, so check the result.

## Pin the image on top of other windows

![A small copy of the annotated settings screenshot floats over the window where a bug report is being written](images/pin.png)

The pin button (⌘⇧P) opens the image in a small window with no frame that stays on top of all other windows. Keep
a reference in view while you write a bug report or fill in a form. Drag it to move, scroll or drag an edge to
resize, and right-click to copy it or make it see-through (100, 70 or 40%). Pins are hidden while Flashcap takes a
screenshot, so they do not end up in it.

## Go back to earlier screenshots in the sidebar

![The sidebar on the left lists the saved screenshots with their names and how long ago they were saved](images/sidebar.png)

The sidebar shows the images in the save folder, newest first. Click one to open it, or drag one into another app
like a file from Finder.

With **Keep annotations editable** turned on in Preferences (off by default), opening a saved image brings back the
original with annotations you can still move and change. The original is kept for 30 days after the last save.

## Copy the text on the screen

On macOS, Flashcap can read Japanese and English text in an image and copy it. If you only want the text, it can
also do it without opening the window: select an area, and the text goes to the clipboard with a notification.
Start it from the menu bar icon (when it is turned on in Preferences), or give it a hotkey in Alfred, Raycast or Keyboard Maestro:

```bash
/Applications/Flashcap.app/Contents/MacOS/flashcap --capture-screen-text
open "flashcap://ocr"
```

The text is read on the Mac.

## Drag the result straight into Slack

Drag the image from the toolbar into Slack or any other app, or copy the image or its file path. Flashcap can also
copy every new screenshot for you (the image or the path). With **Share at 1x** in Preferences, screenshots from a
Retina display are made half size only for the copies that leave the app; the saved file keeps its full size.

## Record part of the screen as MP4 or GIF

On macOS, Flashcap records an area, a window or the whole screen. Afterwards you can cut the start and the end,
and save it as MP4 or as an animated GIF (with the frame rate and half size options). That needs
`ffmpeg`; **Save original (.mov)** keeps the whole recording without it. Flashcap asks before a recording you have
not saved is replaced.

## Update from inside the app

**Check for Updates…** (the Flashcap menu on macOS, or the About section of Preferences) looks for a newer release
on GitHub only when you choose it. If there is one, **Install and Restart** downloads it, checks its signature,
installs it and opens the new version.
