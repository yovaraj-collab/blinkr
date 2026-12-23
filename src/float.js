(() => {
  if (document.pictureInPictureElement) return document.exitPictureInPicture();
  const size = v => v.videoWidth * v.videoHeight;
  const all = [...document.querySelectorAll('video')].filter(v => v.readyState > 0 && size(v) > 0);
  const best = all.sort((a, b) => (a.paused - b.paused) || size(b) - size(a))[0];
  if (!best) return 'none';
  best.disablePictureInPicture = false;
  best.requestPictureInPicture().catch(() => {});
})()
