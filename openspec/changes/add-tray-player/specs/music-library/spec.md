# Spec Delta

## Purpose

Lets the owner find what to play: their YouTube Music playlists, their liked songs, search results,
and an endless radio when the queue runs out.

## ADDED Requirements

### Requirement: Library playlists
The panel SHALL list the playlists in the user's YouTube Music library with title and thumbnail. Opening a playlist SHALL list all of its tracks, loading further pages as the user scrolls.

#### Scenario: Open a playlist
- **WHEN** the user opens the Playlists tab and clicks a playlist
- **THEN** the panel lists its tracks with title, artist, duration and thumbnail

#### Scenario: Long playlist
- **WHEN** a playlist has more tracks than one page returned by YouTube
- **THEN** further tracks load when the user scrolls near the end of the list

#### Scenario: Empty library
- **WHEN** the user has no playlists
- **THEN** the Playlists tab says there are no playlists

### Requirement: Liked songs
The panel SHALL show the user's liked songs as a list that behaves like a playlist.

#### Scenario: Open liked songs
- **WHEN** the user opens the Likes tab
- **THEN** the panel lists the liked songs, newest first, as YouTube Music orders them

### Requirement: Recommended playlists
The Playlists tab SHALL show, after the user's own library playlists, the playlists YouTube Music recommends on its home page for the account, grouped by the home page's shelves and in their order (for example "Mixed for you"). Only items that open as a playlist SHALL be shown; albums, artists and single songs on the home page SHALL be left out. A recommended playlist SHALL open and play like a library playlist.

#### Scenario: Mixes on an empty library
- **WHEN** the user's library has no playlists and the user opens the Playlists tab
- **THEN** the panel shows the recommended playlists under their shelf headings

#### Scenario: Open a mix
- **WHEN** the user clicks a recommended mix
- **THEN** the panel lists its tracks and clicking a track plays it

#### Scenario: Recommendations fail to load
- **WHEN** the home page request fails
- **THEN** the library playlists still show, and the recommendations say they could not be loaded with a Retry button

### Requirement: Generated playlists of new songs
The app SHALL build, on request, three playlists of up to 25 songs the user has not liked yet, each grown from YouTube Music's radio for its own group of liked songs, with no song in two of them. They SHALL be kept on the Mac only, nothing SHALL be created on the account, and they SHALL open and play like any playlist.

#### Scenario: First build
- **WHEN** no generated playlists exist and the user presses the build button
- **THEN** three playlists appear, none of them containing a liked song or a song from another of the three

#### Scenario: After a restart
- **WHEN** the user restarts the app
- **THEN** the same three playlists show without a new build

#### Scenario: Where they show
- **WHEN** the user opens the Playlists tab
- **THEN** the generated playlists are at the top under "Згенеровано для вас", each named after the artists it grew from, with a refresh button

#### Scenario: Rebuild fails
- **WHEN** a rebuild fails
- **THEN** the previous playlists stay and the panel shows the error with a Retry button

### Requirement: Podcasts
The panel SHALL have a Podcasts tab listing the account's podcast lists ("New Episodes" and "Episodes for later"). Opening a list SHALL show its episodes with title, show, duration and artwork, and clicking an episode SHALL play it like a song. Podcast lists SHALL NOT appear in the Playlists tab.

#### Scenario: Open new episodes
- **WHEN** the user opens the Podcasts tab and clicks "New Episodes"
- **THEN** the panel lists the new episodes of the shows the user follows

#### Scenario: Play an episode
- **WHEN** the user clicks an episode
- **THEN** the episode plays and the following episodes of the list are queued after it

#### Scenario: No episodes
- **WHEN** a podcast list has no episodes
- **THEN** the panel says there are no episodes

### Requirement: Like a song
The player SHALL show a heart next to the current track's title, filled when the song is liked on the account. Clicking it SHALL like or unlike the song on the YouTube Music account, and the Likes list SHALL follow the change. Each successful like or unlike SHALL be appended to a local journal on the Mac with the song's id, title, artist and time, so the app keeps its own record of what the user liked. The journal SHALL hold no session data.

#### Scenario: Like the current song
- **WHEN** the user clicks the empty heart while a song plays
- **THEN** the heart fills, the song is liked on the account, appears in Likes, and a "liked" line is added to the local journal

#### Scenario: Unlike
- **WHEN** the user clicks the filled heart
- **THEN** the heart empties, the like is removed on the account, the song leaves Likes, and an "unliked" line is added to the journal

#### Scenario: Like fails
- **WHEN** YouTube rejects the like
- **THEN** the heart returns to its previous state and the panel shows a short message

### Requirement: Search tracks
The panel SHALL search YouTube Music songs by free text and list matching tracks. Search SHALL start when the user presses Enter.

#### Scenario: Search finds tracks
- **WHEN** the user types a query and presses Enter
- **THEN** the panel lists matching songs with title, artist, duration and thumbnail

#### Scenario: Nothing found
- **WHEN** a search returns no songs
- **THEN** the panel says nothing was found

### Requirement: Radio continuation
When the queue runs out, the app SHALL extend it with radio tracks based on the last played track, so playback continues without user action.

#### Scenario: Queue ends
- **WHEN** the last track in the queue finishes
- **THEN** radio tracks based on it are added to the queue and the first of them plays

### Requirement: Unavailable tracks are skipped
Tracks YouTube reports as unavailable SHALL be shown greyed out and SHALL be skipped by playback.

#### Scenario: Region-blocked track in a playlist
- **WHEN** a playlist contains a track that cannot be played
- **THEN** it is shown greyed out and playback moves past it to the next playable track

### Requirement: Library errors are visible
If YouTube's response cannot be understood or the network fails, the affected list SHALL show a short error with a Retry action; the rest of the panel SHALL keep working.

#### Scenario: YouTube changed its response format
- **WHEN** loading playlists fails because the response cannot be parsed
- **THEN** the Playlists tab shows an error with Retry and the current track keeps playing
