import { RATE } from './tones'

let context: AudioContext | null = null

/**
 * Plays 16-bit samples at 48,000 Hz through Web Audio (module 20's answer sounds). Resolves when
 * they have played, or at once when the web view has no audio; never rejects, since a sound that
 * cannot play is nobody's business.
 */
export function playSamples(samples: Int16Array): Promise<void> {
  const Context = typeof globalThis.AudioContext === 'function' ? globalThis.AudioContext : null
  if (!Context || samples.length === 0) return Promise.resolve()
  try {
    context ??= new Context({ sampleRate: RATE })
    const buffer = context.createBuffer(1, samples.length, RATE)
    const data = buffer.getChannelData(0)
    for (let i = 0; i < samples.length; i++) data[i] = samples[i] / 32_768
    const source = context.createBufferSource()
    source.buffer = buffer
    source.connect(context.destination)
    return new Promise((resolve) => {
      source.onended = () => resolve()
      source.start()
    })
  } catch {
    return Promise.resolve()
  }
}
