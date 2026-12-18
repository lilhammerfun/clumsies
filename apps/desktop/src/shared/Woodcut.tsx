import rings from '../assets/growth.webp'

export function Woodcut() {
  return (
    <div className="woodcut-frame" aria-hidden="true">
      <div className="woodcut"><img src={rings} alt="" draggable="false" /></div>
    </div>
  )
}
