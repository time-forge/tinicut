# Projects

TiniCut opens on **Home**, the list of your projects, newest edit first. **Settings** in the left column holds the AI
agent connection ([AI agent](ai-agent.md)).

## Create or import

- **Create project**: starts an empty timeline.
- **Import project file**: opens a `.json` project file (for example one someone sent you). Importing the same file
  again reopens the project you already have, with your edits.

A project file can point to any media file on your computer, so open files from people you trust. TiniCut checks
every file it opens. Values must be within its limits (for example frames up to 8K, 120 fps, 24 hours), or the file
does not open. Effects must come from TiniCut's list; a project that names another effect opens, but its preview and
export stop with a message naming the effect, until you remove it.

## Work with the list

- Click a card to open the project. **Search projects** (top right) filters by name.
- A card's menu: **Rename**, **Duplicate** (a copy that shares the media), **Move to trash**.
- **Trash** (left): **Restore** a project, or **Delete forever**. Your media files are never deleted.

## Saving

You do not need to save: TiniCut saves about one second after your last change, when you go back to **Home**, and
when you close the window. The top bar shows "Saved to library". The disk button in the top bar saves at once.

## Project files

The top bar's **folder** button opens a `.json` project file; the **file +** button saves the open project as a `.json`
file, to share it or keep a copy outside the library. Paths to media are stored relative to that file.

## Project settings

With nothing selected, the inspector shows the project format: aspect ratio and size, and frame rate. The player's
pickers change the same values.
