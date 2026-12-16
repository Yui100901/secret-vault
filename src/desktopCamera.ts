import { api, VaultError, type TotpReview } from './api'

// Use the existing native QR decoder. A camera frame never becomes an image
// URL, a file, or a React state value. Only one frame may be in flight.
function sample(video: HTMLVideoElement, ctx: CanvasRenderingContext2D) {
  const scale = Math.min(1, 720 / Math.max(video.videoWidth, video.videoHeight))
  const width = Math.round(video.videoWidth * scale)
  const height = Math.round(video.videoHeight * scale)
  if (Math.min(width, height) < 21) throw new VaultError('UNSUPPORTED')
  const canvas = ctx.canvas
  canvas.width = width
  canvas.height = height
  ctx.drawImage(video, 0, 0, width, height)
  const rgba = ctx.getImageData(0, 0, width, height).data
  ctx.clearRect(0, 0, width, height)
  try {
    // Compact the luminance plane in place and chunk it for the WebView's
    // function argument limit.
    const count = width * height
    for (let i = 0, j = 0; i < count; i++, j += 4) {
      rgba[i] = (77 * rgba[j] + 150 * rgba[j + 1] + 29 * rgba[j + 2]) >> 8
    }
    let binary = ''
    for (let i = 0; i < count; i += 8192) {
      binary += String.fromCharCode(...rgba.subarray(i, Math.min(i + 8192, count)))
    }
    return { width, height, luma: btoa(binary) }
  } finally {
    rgba.fill(0)
  }
}

function stop(stream: MediaStream) {
  for (const track of stream.getTracks()) track.stop()
}

export function scanDesktopCamera(video: HTMLVideoElement, version: string, signal: AbortSignal) {
  return new Promise<TotpReview>((resolve, reject) => {
    let stream: MediaStream | undefined
    let timer: number | undefined
    let finished = false
    const deadline = window.setTimeout(() => fail(new VaultError('EXPIRED')), 60_000)

    function finish() {
      finished = true
      window.clearTimeout(deadline)
      window.clearTimeout(timer)
      signal.removeEventListener('abort', cancel)
      document.removeEventListener('visibilitychange', visibility)
      window.removeEventListener('blur', cancel)
      if (stream) stop(stream)
      video.srcObject = null
    }
    function fail(error: unknown) {
      if (finished) return
      finish()
      reject(error)
    }
    function cancel() { fail(new VaultError('CANCELLED')) }
    function visibility() { if (document.hidden) cancel() }

    async function open() {
      if (signal.aborted || document.hidden) return cancel()
      signal.addEventListener('abort', cancel)
      document.addEventListener('visibilitychange', visibility)
      const ctx = document.createElement('canvas').getContext('2d', { willReadFrequently: true })
      if (!ctx || !navigator.mediaDevices?.getUserMedia) throw new VaultError('UNSUPPORTED')
      await api.prepareCamera(version)
      if (finished) return
      const source = await navigator.mediaDevices.getUserMedia({
        video: { facingMode: { ideal: 'environment' } }, audio: false,
      })
      // Permission prompts can complete after cancellation or vault lock.
      if (finished) return stop(source)
      stream = source
      for (const track of source.getVideoTracks()) {
        track.addEventListener('ended', () => fail(new VaultError('UNSUPPORTED')), { once: true })
      }
      video.srcObject = source
      await video.play()
      if (finished) return
      window.addEventListener('blur', cancel)
      async function tick() {
        if (finished) return
        if (document.hidden) return cancel()
        if (video.readyState >= 2) {
          const { width, height, luma } = sample(video, ctx!)
          const review = await api.scanFrame(version, width, height, luma)
          if (finished) {
            if (review?.token) void api.dismissTotp(review.token).catch(() => {})
            return
          }
          if (review) {
            finish()
            resolve(review)
            return
          }
        }
        timer = window.setTimeout(() => void tick().catch(fail), 200)
      }
      await tick()
    }
    void open().catch(fail)
  })
}
