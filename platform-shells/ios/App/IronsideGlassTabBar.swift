import UIKit

/// Native iOS Glassic Design (Liquid Glass on iOS 26+, ultra-thin material fallback on earlier
/// iOS) floating pill TabBar hosted by the iOS Platform Embedder. Non-iOS targets continue to
/// render the unified cross-platform GPU floating bar.
final class IronsideGlassTabBar: UIView {
    struct Item {
        let id: String
        let title: String
        let symbol: String
        let isAction: Bool
    }

    private static let items: [Item] = [
        Item(id: "tab:today", title: "Today", symbol: "sun.max.fill", isAction: false),
        Item(id: "tab:sheet", title: "", symbol: "plus", isAction: true),
        Item(id: "tab:shelf", title: "My shelf", symbol: "square.stack.fill", isAction: false),
        Item(id: "tab:history", title: "10k", symbol: "clock.arrow.circlepath", isAction: false),
    ]

    var onSelect: ((String) -> Void)?

    private let effectView: UIVisualEffectView
    private let selectionPill = UIView()
    private let stack = UIStackView()
    private var buttons: [UIButton] = []
    private var selectedIndex: Int = 0
    private var isDrawerHidden: Bool = false
    private let haptic = UIImpactFeedbackGenerator(style: .light)

    override init(frame: CGRect) {
        if #available(iOS 26.0, *) {
            let glass = UIGlassEffect(style: .regular)
            glass.isInteractive = true
            self.effectView = UIVisualEffectView(effect: glass)
        } else {
            self.effectView = UIVisualEffectView(effect: UIBlurEffect(style: .systemUltraThinMaterial))
        }
        super.init(frame: frame)
        setupChrome()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    private func setupChrome() {
        backgroundColor = .clear
        layer.shadowColor = UIColor.black.cgColor
        layer.shadowOpacity = 0.14
        layer.shadowRadius = 20
        layer.shadowOffset = CGSize(width: 0, height: 8)

        effectView.translatesAutoresizingMaskIntoConstraints = false
        effectView.layer.cornerRadius = 32
        effectView.clipsToBounds = true
        if #unavailable(iOS 26.0) {
            effectView.layer.borderWidth = 0.75
            effectView.layer.borderColor = UIColor.white.withAlphaComponent(0.35).cgColor
        }
        addSubview(effectView)

        selectionPill.layer.cornerRadius = 24
        selectionPill.isUserInteractionEnabled = false
        effectView.contentView.addSubview(selectionPill)

        stack.axis = .horizontal
        stack.alignment = .center
        stack.distribution = .equalSpacing
        stack.spacing = 4
        stack.translatesAutoresizingMaskIntoConstraints = false
        effectView.contentView.addSubview(stack)

        NSLayoutConstraint.activate([
            effectView.leadingAnchor.constraint(equalTo: leadingAnchor),
            effectView.trailingAnchor.constraint(equalTo: trailingAnchor),
            effectView.topAnchor.constraint(equalTo: topAnchor),
            effectView.bottomAnchor.constraint(equalTo: bottomAnchor),
            stack.leadingAnchor.constraint(equalTo: effectView.contentView.leadingAnchor, constant: 8),
            stack.trailingAnchor.constraint(equalTo: effectView.contentView.trailingAnchor, constant: -8),
            stack.topAnchor.constraint(equalTo: effectView.contentView.topAnchor, constant: 6),
            stack.bottomAnchor.constraint(equalTo: effectView.contentView.bottomAnchor, constant: -6),
        ])

        for (idx, item) in Self.items.enumerated() {
            let btn = makeButton(item: item, tag: idx)
            buttons.append(btn)
            stack.addArrangedSubview(btn)
        }
        updatePalette()
    }

    private func makeButton(item: Item, tag: Int) -> UIButton {
        let btn = UIButton(type: .system)
        btn.tag = tag
        var cfg = UIButton.Configuration.plain()
        let symCfg = UIImage.SymbolConfiguration(pointSize: item.isAction ? 17 : 13, weight: .semibold)
        cfg.image = UIImage(systemName: item.symbol, withConfiguration: symCfg)
        if item.isAction {
            cfg.cornerStyle = .capsule
            cfg.contentInsets = NSDirectionalEdgeInsets(top: 10, leading: 12, bottom: 10, trailing: 12)
            btn.widthAnchor.constraint(equalToConstant: 44).isActive = true
            btn.heightAnchor.constraint(equalToConstant: 44).isActive = true
        } else {
            cfg.title = item.title
            cfg.imagePadding = 5
            cfg.contentInsets = NSDirectionalEdgeInsets(top: 10, leading: 12, bottom: 10, trailing: 12)
            cfg.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer { attrs in
                var next = attrs
                next.font = .systemFont(ofSize: 13, weight: .semibold)
                return next
            }
            btn.heightAnchor.constraint(equalToConstant: 48).isActive = true
        }
        btn.configuration = cfg
        btn.addTarget(self, action: #selector(handleTap(_:)), for: .touchUpInside)
        return btn
    }

    @objc private func handleTap(_ sender: UIButton) {
        let idx = sender.tag
        guard idx >= 0 && idx < Self.items.count else { return }
        haptic.impactOccurred()
        let item = Self.items[idx]
        if !item.isAction {
            selectedIndex = idx
            updateSelection(animated: true)
        } else {
            UIView.animate(withDuration: 0.12, animations: {
                sender.transform = CGAffineTransform(scaleX: 0.9, y: 0.9)
            }) { _ in
                UIView.animate(withDuration: 0.25, delay: 0, usingSpringWithDamping: 0.65, initialSpringVelocity: 0.5) {
                    sender.transform = .identity
                }
            }
        }
        onSelect?(item.id)
    }

    func setDrawerHidden(_ hidden: Bool) {
        guard isDrawerHidden != hidden else { return }
        isDrawerHidden = hidden
        isUserInteractionEnabled = !hidden
        UIView.animate(
            withDuration: 0.32,
            delay: 0,
            usingSpringWithDamping: 0.86,
            initialSpringVelocity: 0.2,
            options: [.allowUserInteraction, .beginFromCurrentState]
        ) {
            self.alpha = hidden ? 0.0 : 1.0
            self.transform = hidden ? CGAffineTransform(translationX: 0, y: 32) : .identity
        }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        updateSelection(animated: false)
    }

    override func traitCollectionDidChange(_ previousTraitCollection: UITraitCollection?) {
        super.traitCollectionDidChange(previousTraitCollection)
        updatePalette()
    }

    private func updatePalette() {
        let dark = traitCollection.userInterfaceStyle == .dark
        selectionPill.backgroundColor = dark
            ? UIColor.white.withAlphaComponent(0.18)
            : UIColor.black.withAlphaComponent(0.10)
        for (idx, btn) in buttons.enumerated() {
            let item = Self.items[idx]
            if item.isAction {
                let bg = dark ? UIColor(red: 0.97, green: 0.84, blue: 0.39, alpha: 1) : UIColor(white: 0.08, alpha: 1)
                var cfg = btn.configuration
                cfg?.baseBackgroundColor = bg
                cfg?.baseForegroundColor = dark ? UIColor(white: 0.08, alpha: 1) : .white
                cfg?.background.backgroundColor = bg
                cfg?.background.cornerRadius = 22
                btn.configuration = cfg
            } else {
                btn.tintColor = idx == selectedIndex
                    ? (dark ? .white : UIColor(white: 0.06, alpha: 1))
                    : (dark ? UIColor.white.withAlphaComponent(0.72) : UIColor.black.withAlphaComponent(0.62))
            }
        }
    }

    private func updateSelection(animated: Bool) {
        guard selectedIndex < buttons.count else { return }
        let target = buttons[selectedIndex]
        let frameInContent = stack.convert(target.frame, to: effectView.contentView)
        guard frameInContent.width > 1 else { return }
        let apply = {
            self.selectionPill.frame = frameInContent
            self.updatePalette()
        }
        if animated {
            UIView.animate(
                withDuration: 0.36,
                delay: 0,
                usingSpringWithDamping: 0.78,
                initialSpringVelocity: 0.4,
                options: [.allowUserInteraction, .beginFromCurrentState],
                animations: apply
            )
        } else {
            apply()
        }
    }

    static func install(in host: UIView, onSelect: @escaping (String) -> Void) -> IronsideGlassTabBar {
        let bar = IronsideGlassTabBar(frame: .zero)
        bar.translatesAutoresizingMaskIntoConstraints = false
        bar.onSelect = onSelect
        host.addSubview(bar)
        NSLayoutConstraint.activate([
            bar.leadingAnchor.constraint(equalTo: host.leadingAnchor, constant: 16),
            bar.trailingAnchor.constraint(equalTo: host.trailingAnchor, constant: -16),
            bar.bottomAnchor.constraint(equalTo: host.safeAreaLayoutGuide.bottomAnchor, constant: -4),
            bar.heightAnchor.constraint(equalToConstant: 62),
        ])
        return bar
    }
}
