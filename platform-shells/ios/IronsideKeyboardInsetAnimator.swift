import QuartzCore
import UIKit

/// Synchronizes iOS soft-keyboard show/hide animations frame-by-frame using `CADisplayLink`
/// matched to the system keyboard duration and timing curve, eliminating sudden inset jumps.
final class IronsideKeyboardInsetAnimator: NSObject {
    private weak var hostView: UIView?
    private let onHeightChanged: (CGFloat) -> Void

    private var displayLink: CADisplayLink?
    private var startTime: CFTimeInterval = 0
    private var duration: CFTimeInterval = 0
    private var curveRaw: Int = UIView.AnimationCurve.easeInOut.rawValue
    private var startHeight: CGFloat = 0
    private var targetHeight: CGFloat = 0
    private var currentHeight: CGFloat = 0

    init(hostView: UIView, onHeightChanged: @escaping (CGFloat) -> Void) {
        self.hostView = hostView
        self.onHeightChanged = onHeightChanged
        super.init()

        let nc = NotificationCenter.default
        nc.addObserver(
            self,
            selector: #selector(handleKeyboardWillChangeFrame(_:)),
            name: UIResponder.keyboardWillChangeFrameNotification,
            object: nil
        )
        nc.addObserver(
            self,
            selector: #selector(handleKeyboardWillHide(_:)),
            name: UIResponder.keyboardWillHideNotification,
            object: nil
        )
    }

    @objc private func handleKeyboardWillChangeFrame(_ note: Notification) {
        guard let info = note.userInfo,
              let endFrame = info[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect
        else { return }

        let nextHeight: CGFloat
        if let view = hostView {
            let localEnd = view.convert(endFrame, from: nil)
            let overlap = max(0, view.bounds.maxY - localEnd.minY)
            nextHeight = overlap
        } else {
            nextHeight = endFrame.height
        }

        let animDuration = (info[UIResponder.keyboardAnimationDurationUserInfoKey] as? Double) ?? 0.25
        let curve = (info[UIResponder.keyboardAnimationCurveUserInfoKey] as? Int)
            ?? UIView.AnimationCurve.easeInOut.rawValue
        animate(to: nextHeight, duration: animDuration, curveRaw: curve)
    }

    @objc private func handleKeyboardWillHide(_ note: Notification) {
        let info = note.userInfo
        let animDuration = (info?[UIResponder.keyboardAnimationDurationUserInfoKey] as? Double) ?? 0.25
        let curve = (info?[UIResponder.keyboardAnimationCurveUserInfoKey] as? Int)
            ?? UIView.AnimationCurve.easeInOut.rawValue
        animate(to: 0, duration: animDuration, curveRaw: curve)
    }

    private func animate(to nextHeight: CGFloat, duration: Double, curveRaw: Int) {
        if duration <= 0.001 || abs(nextHeight - currentHeight) < 0.5 {
            stopDisplayLink()
            currentHeight = nextHeight
            targetHeight = nextHeight
            onHeightChanged(nextHeight)
            return
        }

        self.startHeight = currentHeight
        self.targetHeight = nextHeight
        self.duration = duration
        self.curveRaw = curveRaw
        self.startTime = CACurrentMediaTime()

        if displayLink == nil {
            let link = CADisplayLink(target: self, selector: #selector(onTick(_:)))
            if #available(iOS 15.0, *) {
                link.preferredFrameRateRange = CAFrameRateRange(minimum: 60, maximum: 120, preferred: 120)
            }
            link.add(to: .main, forMode: .common)
            displayLink = link
        }
    }

    @objc private func onTick(_ link: CADisplayLink) {
        let elapsed = CACurrentMediaTime() - startTime
        let rawT = min(1.0, max(0.0, elapsed / max(0.001, duration)))
        let eased = evaluateCurve(t: rawT, curveRaw: curveRaw)
        currentHeight = startHeight + (targetHeight - startHeight) * CGFloat(eased)
        onHeightChanged(currentHeight)

        if rawT >= 1.0 {
            currentHeight = targetHeight
            stopDisplayLink()
        }
    }

    private func evaluateCurve(t: Double, curveRaw: Int) -> Double {
        switch curveRaw {
        case UIView.AnimationCurve.linear.rawValue:
            return t
        case UIView.AnimationCurve.easeIn.rawValue:
            return t * t * t
        case UIView.AnimationCurve.easeOut.rawValue:
            let inv = 1.0 - t
            return 1.0 - inv * inv * inv
        case 7:
            // UIKit's private keyboard spring-like deceleration curve (fast launch, smooth settle).
            let inv = 1.0 - t
            return 1.0 - inv * inv * inv * inv
        default:
            return t < 0.5 ? 4.0 * t * t * t : 1.0 - pow(-2.0 * t + 2.0, 3.0) / 2.0
        }
    }

    private func stopDisplayLink() {
        displayLink?.invalidate()
        displayLink = nil
    }

    deinit {
        NotificationCenter.default.removeObserver(self)
        stopDisplayLink()
    }
}
