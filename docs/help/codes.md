# Short codes

A code is a few characters that become a longer text as soon as you have typed them, in any app. You could make `;mail` become your address.

## Add one

Open **Settings → Shortcuts** and find **Short codes**. Click **Add code**, write the code and the text, and click **Save**. The text can have several lines. **Try it here** shows what a code becomes.

A code has 2 to 32 characters and no spaces, and there can be 200 codes. Starting it with a sign such as `;` keeps it from turning up by accident. A code of letters is not replaced in the middle of a word.

In the text you can write:

| Write | You get |
| --- | --- |
| `{date}` | today, such as 2026-12-26 |
| `{time}` | the time, such as 14:05 |
| `{clipboard}` | what you copied last, as text |
| `{cursor}` | nothing: the cursor ends up here |

A line break is typed as the Enter key on X11 and Windows. In a chat, Enter may send the message.

## Codes and passwords

Codes are not replaced in password fields, but some apps do not tell which fields are for passwords. There, a password that contains one of your codes would be changed. So codes are also off in terminals, password managers and remote desktops. Under **Apps where codes are off** you can add other apps or remove one. On X11, nothing is replaced while a lock screen, a password window or an open menu holds the keyboard.

What you type is only held in memory, never more of it than the longest code, and is thrown away when you click, switch window, press Enter, Tab or an arrow, stop typing for five seconds or hold a key until it repeats. It is not saved or sent anywhere. The codes and their texts are saved on your computer, so do not put a password in one.

## Where it works

| Where | Codes |
| --- | --- |
| Linux with an X11 desktop | work |
| Our session with its own window manager | work in most newer apps. Older X11 apps keep the code |
| Windows | built, not tried yet |
| Other Wayland desktops and macOS | do not work |
