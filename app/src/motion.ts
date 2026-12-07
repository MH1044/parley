/**
 * Whether the system asks for reduced motion (module 20): then the verdict and the goal ring get
 * no animation class at all, on top of the stylesheet turning every animation off.
 */
export function reducedMotion(): boolean {
  return (
    typeof window !== 'undefined' &&
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches
  )
}
