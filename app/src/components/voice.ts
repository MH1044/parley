import { createContext } from 'react'

/**
 * Whether the course language has a voice (module 16): without one, Play and Slow are hidden and
 * autoplay makes no attempt. True unless a screen says otherwise, so a screen that does not know
 * keeps its buttons.
 */
export const VoiceContext = createContext(true)
