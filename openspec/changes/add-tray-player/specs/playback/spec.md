# Spec Delta

## Purpose

Plays music natively, without a browser: single tracks and queues, at the best quality the Premium
account gets, fast to start and without loading pauses between tracks.

## ADDED Requirements

### Requirement: Play from a list
Clicking a track in a playlist, the liked songs or search results SHALL start playing it and SHALL set the queue to that list from the clicked track onward.

#### Scenario: Click a track in a playlist
- **WHEN** the user clicks the third track of a playlist
- **THEN** that track plays and tracks four onward of the playlist follow it in the queue

### Requirement: Transport controls
The panel SHALL offer play/pause, previous, next, a seek bar with elapsed and total time, and a volume control.

#### Scenario: Previous restarts a long-playing track
- **WHEN** the current track has played more than 3 seconds and the user presses Previous
- **THEN** the current track restarts from the beginning

#### Scenario: Previous goes back
- **WHEN** the current track has played 3 seconds or less and the user presses Previous
- **THEN** the previous track in the queue plays

#### Scenario: Seek
- **WHEN** the user drags the seek bar to a position
- **THEN** playback continues from that position

### Requirement: Queue view
The panel SHALL show the upcoming tracks of the queue; clicking one SHALL jump to it.

#### Scenario: Jump in the queue
- **WHEN** the user clicks the fifth upcoming track in the Queue tab
- **THEN** that track plays and the queue continues after it

### Requirement: Best available audio quality
The app SHALL pick audio formats in this order of preference: Opus about 256 kbps (774), Opus about 160 kbps (251), AAC 256 kbps (141), AAC 128 kbps (140). No video SHALL be downloaded.

#### Scenario: Premium format available
- **WHEN** YouTube offers format 774 for the track
- **THEN** the app plays format 774

#### Scenario: Only AAC 128 available
- **WHEN** YouTube offers none of 774, 251 or 141
- **THEN** the app plays format 140

### Requirement: Fast start
A track whose stream link is already prepared SHALL start sounding within 2 seconds of the click. A track without a prepared link MAY take longer; the panel SHALL show that it is loading.

#### Scenario: Prepared track
- **WHEN** the user clicks a track whose link was prepared in the background
- **THEN** sound starts within 2 seconds

#### Scenario: Unprepared track
- **WHEN** the user clicks a track whose link is not prepared
- **THEN** the track shows a loading state until sound starts

### Requirement: Upcoming tracks prepared ahead
While a track plays, the app SHALL prepare the stream link and the start of the audio of the next track in the queue. When a list is opened, it SHALL prepare links for its first 5 tracks in the background, one request at a time. Prepared links SHALL be reused until they expire.

#### Scenario: No loading pause between tracks
- **WHEN** a track ends and the next track in the queue was prepared
- **THEN** the next track starts with no audible loading pause

### Requirement: Expired stream link recovery
If a stream link is rejected as expired or forbidden, the app SHALL get a fresh link once and continue from the same position.

#### Scenario: Link expired after a long pause
- **WHEN** the user resumes a track paused for several hours and the stream link is rejected
- **THEN** a fresh link is fetched and playback resumes from the paused position

### Requirement: Failing track is skipped
If a track cannot be played after the retry, the app SHALL show a short error for it and move to the next track.

#### Scenario: Extraction fails
- **WHEN** yt-dlp fails for a track twice
- **THEN** the panel shows that the track could not be played and the next track plays

### Requirement: Light on memory
During playback the app's own process SHALL stay within 100 MB of resident memory; short-lived yt-dlp runs are not counted.

#### Scenario: One hour of playback
- **WHEN** the app has played a playlist for an hour
- **THEN** Activity Monitor shows the app's process under 100 MB
