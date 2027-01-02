import UIKit
#if canImport(IronsideShell)
import IronsideShell
#endif

@main
final class IronsideAppDelegate: UIResponder, UIApplicationDelegate {
    func application(
        _ application: UIApplication,
        didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]? = nil
    ) -> Bool {
        true
    }

    func application(
        _ application: UIApplication,
        configurationForConnecting connectingSceneSession: UISceneSession,
        options: UIScene.ConnectionOptions
    ) -> UISceneConfiguration {
        let config = UISceneConfiguration(
            name: "Default Configuration",
            sessionRole: connectingSceneSession.role
        )
        config.delegateClass = IronsideSceneDelegate.self
        return config
    }
}

final class IronsideSceneDelegate: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?
    private var daypulseTabBar: IronsideGlassTabBar?

    func scene(
        _ scene: UIScene,
        willConnectTo session: UISceneSession,
        options connectionOptions: UIScene.ConnectionOptions
    ) {
        guard let windowScene = scene as? UIWindowScene else { return }
        let window = UIWindow(windowScene: windowScene)
        let rootVC = IronsideViewController(registeredAppName: "daypulse")
        rootVC.onHostViewReady = { [weak self] hostView, controller in
            self?.daypulseTabBar = IronsideGlassTabBar.install(in: hostView) { [weak controller] tabValue in
                controller?.dispatchNativeControlSelection(value: tabValue)
            }
        }
        rootVC.onVisibleNativeControlsChanged = { [weak self] hasVisible in
            self?.daypulseTabBar?.setDrawerHidden(hasVisible)
        }
        for urlContext in connectionOptions.urlContexts {
            rootVC.handleIncomingUrl(urlContext.url)
        }
        window.rootViewController = rootVC
        window.makeKeyAndVisible()
        self.window = window
    }

    func scene(_ scene: UIScene, openURLContexts URLContexts: Set<UIOpenURLContext>) {
        guard let rootVC = window?.rootViewController as? IronsideViewController else { return }
        for urlContext in URLContexts {
            rootVC.handleIncomingUrl(urlContext.url)
        }
    }
}
