// The best video of the page goes into a small window that stays on top, or comes back from it.
(async () => {
  if (document.pictureInPictureElement) return document.exitPictureInPicture().then(() => true)
  const videos = []
  const look = root => {
    for (const element of root.querySelectorAll('*')) {
      if (element.tagName === 'VIDEO' && element.videoWidth) videos.push(element)
      if (element.shadowRoot) look(element.shadowRoot)
    }
  }
  look(document)
  const worth = video => {
    const { width, height } = video.getBoundingClientRect()
    return width * height * (video.paused ? 1 : 100)
  }
  const video = videos.sort((a, b) => worth(b) - worth(a))[0]
  if (!video) return false
  video.disablePictureInPicture = false // the choice is the user's
  await video.requestPictureInPicture()
  return true
})()
