# Spec Delta

## Purpose

Lets the owner control the player without opening the panel: keyboard media keys and the Now Playing
block in macOS Control Center.

## ADDED Requirements

### Requirement: Media keys
The keyboard's play/pause, next and previous media keys SHALL control the player whether the panel is open or closed.

#### Scenario: Pause with the keyboard
- **WHEN** a track plays, the panel is closed and the user presses the play/pause key
- **THEN** playback pauses

#### Scenario: Next with the keyboard
- **WHEN** the user presses the next-track key
- **THEN** the next track in the queue plays

### Requirement: Now Playing information
While a track is loaded, macOS Now Playing SHALL show its title, artist, artwork, duration, elapsed time and playing or paused state, and SHALL update when the track or state changes.

#### Scenario: Track changes
- **WHEN** playback moves to the next track
- **THEN** Control Center shows the new track's title, artist and artwork

#### Scenario: Pause from Control Center
- **WHEN** the user presses pause in Control Center
- **THEN** playback pauses and the panel shows the paused state

### Requirement: Seek from Control Center
Dragging the progress bar in Now Playing SHALL seek the current track.

#### Scenario: Seek from Control Center
- **WHEN** the user drags the Now Playing progress bar to 1:30
- **THEN** playback continues from 1:30
