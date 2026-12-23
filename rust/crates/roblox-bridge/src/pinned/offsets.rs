// Generated from RobloxBridge/detail. Do not edit by hand.
// Mirror of pinned_external_2750.hpp + pinned_offsets_all_2750.hpp.
#![allow(non_snake_case, non_upper_case_globals)]

pub mod AnimationTrack {
    pub const Looped: usize = 0xcd;
    pub const Speed: usize = 0xbc;
    pub const TimePosition: usize = 0xc0;
}
pub mod Atmosphere {
    pub const Color: usize = 0xa0;
    pub const Decay: usize = 0xac;
    pub const Density: usize = 0xb8;
    pub const Glare: usize = 0xbc;
    pub const Haze: usize = 0xc0;
    pub const Offset: usize = 0xc4;
}
pub mod Attachment {
    pub const Axis: usize = 0xa0;
    pub const Position: usize = 0xac;
    pub const SecondaryAxis: usize = 0xb8;
    pub const Visible: usize = 0xc4;
}
pub mod BasePart {
    pub const CastShadow: usize = 0x118;
    pub const Color3: usize = 0x114;
    pub const Locked: usize = 0x119;
    pub const Massless: usize = 0x11a;
    pub const Primitive: usize = 0x168;
    pub const Reflectance: usize = 0xec;
    pub const Shape: usize = 0x1A9;
    pub const Transparency: usize = 0x110;
}
pub mod Beam {
    pub const Attachment0: usize = 0x140;
    pub const Attachment1: usize = 0x150;
    pub const Brightness: usize = 0x160;
    pub const Color: usize = 0xe0;
    pub const CurveSize0: usize = 0x164;
    pub const CurveSize1: usize = 0x168;
    pub const Enabled: usize = 0x194;
    pub const FaceCamera: usize = 0x195;
    pub const LightEmission: usize = 0x16c;
    pub const LightInfluence: usize = 0x170;
    pub const LocalTransparencyModifier: usize = 0x174;
    pub const Segments: usize = 0x178;
    pub const Texture: usize = 0x118;
    pub const TextureLength: usize = 0x17c;
    pub const TextureMode: usize = 0x180;
    pub const TextureSpeed: usize = 0x184;
    pub const Transparency: usize = 0xa0;
    pub const Width0: usize = 0x188;
    pub const Width1: usize = 0x18c;
    pub const ZOffset: usize = 0x190;
}
pub mod BloomEffect {
    pub const Enabled: usize = 0x98;
    pub const Intensity: usize = 0x9c;
    pub const Size: usize = 0xa0;
    pub const Threshold: usize = 0xa4;
}
pub mod BlurEffect {
    pub const Enabled: usize = 0x98;
    pub const Size: usize = 0x9c;
}
pub mod Camera {
    pub const CFrame: usize = 0xb8;
    pub const CameraSubject: usize = 0xa8;
    pub const CameraType: usize = 0x118;
    pub const DiagonalFieldOfView: usize = 0x11c;
    pub const FieldOfView: usize = 0x120;
    pub const FieldOfViewMode: usize = 0x124;
    pub const Focus: usize = 0xe8;
    pub const HeadLocked: usize = 0x144;
    pub const HeadScale: usize = 0x128;
    pub const ImagePlaneDepth: usize = 0x2CC;
    pub const MaxAxisFieldOfView: usize = 0x12c;
    pub const NearPlaneZ: usize = 0x130;
    pub const OrthographicMode: usize = 0x134;
    pub const OrthographicSize: usize = 0x138;
    pub const Position: usize = 0xDC;
    pub const ProjectionType: usize = 0x13c;
    pub const Rotation: usize = 0xB8;
    pub const VRTiltAndRollEnabled: usize = 0x145;
    pub const ViewStretch: usize = 0x140;
    pub const ViewportInsetMax: usize = 0x288;
    pub const ViewportInsetMin: usize = 0x280;
    pub const ViewportInt16: usize = 0x27C;
    pub const ViewportRectMax: usize = 0x2BC;
    pub const ViewportRectMin: usize = 0x2B4;
    pub const ViewportSize: usize = 0x2BC;
    pub const ViewportSpoof: usize = 0x27C;
    pub const Viewport_Height: usize = 0x2C0;
    pub const Viewport_Width: usize = 0x2BC;
}
pub mod CharacterMesh {
    pub const BaseTextureId: usize = 0xB0;
}
pub mod ChildrenHolder {
    pub const Begin: usize = 0x0;
    pub const End: usize = 0x8;
}
pub mod ClassDescriptor {
    pub const ClassName: usize = 0x8;
    pub const PropertyDescriptors: usize = 0x40;
}
pub mod ClickDetector {
    pub const MaxActivationDistance: usize = 0xc8;
}
pub mod Clothing {
    pub const Color3: usize = 0xf8;
}
pub mod ColorCorrectionEffect {
    pub const Brightness: usize = 0xd4;
    pub const Contrast: usize = 0xdc;
    pub const Enabled: usize = 0x98;
    pub const TintColor: usize = 0xc8;
}
pub mod ColorGradingEffect {
    pub const Enabled: usize = 0x98;
    pub const TonemapperPreset: usize = 0x9c;
}
pub mod DataModel {
    pub const CreatorId: usize = 0x180;
    pub const CreatorType: usize = 0x1a0;
    pub const Environment: usize = 0xf0;
    pub const ForceR15: usize = 0x1b0;
    pub const GameId: usize = 0x188;
    pub const GearGenreSetting: usize = 0x74c;
    pub const JobId: usize = 0x108;
    pub const MatchmakingType: usize = 0x1a8;
    pub const PlaceId: usize = 0x190;
    pub const PlaceVersion: usize = 0x1ac;
    pub const ServerRegion: usize = 0x120;
    pub const Workspace: usize = 0x150;
}
pub mod DepthOfFieldEffect {
    pub const Enabled: usize = 0x98;
    pub const FarIntensity: usize = 0x9c;
    pub const FocusDistance: usize = 0xa0;
    pub const InFocusRadius: usize = 0xa4;
    pub const NearIntensity: usize = 0xa8;
}
pub mod Descriptor {
    pub const Name: usize = 0x8;
}
pub mod Descriptors {
    pub const kWorldRootFindPartOnRayWithIgnoreListDescriptorRva: usize = 0x774A3C0;
    pub const kWorldRootFindPartOnRayWithIgnoreListDescriptorRvaBoundFn: usize = 0x5DB0078;
    pub const kWorldRootRaycastDescriptorRva: usize = 0x77497E8;
    pub const kWorldRootRaycastDescriptorRvaBoundFn: usize = 0x5DB4E70;
}
pub mod DragDetector {
    pub const ActivatedCursorIcon: usize = 0x170;
    pub const CursorIcon: usize = 0xa0;
    pub const MaxActivationDistance: usize = 0xc8;
    pub const MaxDragAngle: usize = 0x260;
    pub const MaxDragTranslation: usize = 0x224;
    pub const MaxForce: usize = 0x264;
    pub const MaxTorque: usize = 0x268;
    pub const MinDragAngle: usize = 0x26c;
    pub const MinDragTranslation: usize = 0x230;
    pub const Responsiveness: usize = 0x278;
}
pub mod FakeDataModel {
    pub const RealDataModel: usize = 0x1F0;
}
pub mod FastLog {
    pub const AbuseReport: usize = 0x73cc618;
    pub const AdContentLoaderLog: usize = 0x739a118;
    pub const AdGuiLog: usize = 0x739a200;
    pub const AdOpportunityTracker: usize = 0x739a3a8;
    pub const AdService: usize = 0x739a430;
    pub const AdaptiveConfig: usize = 0x7403da8;
    pub const AdornRenderStats: usize = 0x73e1198;
    pub const AdornVB: usize = 0x73e11d8;
    pub const AdornableLifetime: usize = 0x73e1188;
    pub const AdsCache: usize = 0x7399e08;
    pub const AdsLifecycleManager: usize = 0x739aa98;
    pub const AdsTelemetryLogs: usize = 0x739ac50;
    pub const AerodynamicsLogs: usize = 0x73a5df8;
    pub const AgeCheck: usize = 0x73e3e00;
    pub const Always: usize = 0x7424a10;
    pub const AnalyticsDeferredEphemeralReportingDiagnostic: usize = 0x73791c8;
    pub const AnalyticsDeferredReporterDiagnostic: usize = 0x7379228;
    pub const AnalyticsLog: usize = 0x73791f0;
    pub const AnalyticsService: usize = 0x73e0b08;
    pub const Android: usize = 0x7378dc8;
    pub const AndroidAchievementImpl: usize = 0x741a488;
    pub const AndroidAppRatingPromptProtocol: usize = 0x741a4f0;
    pub const AndroidAppUpdate: usize = 0x740b628;
    pub const AndroidGLView: usize = 0x7378d10;
    pub const AndroidInferredCrashBacktraceReport: usize = 0x740b600;
    pub const AndroidLibLoader: usize = 0x7392070;
    pub const AndroidMarshaller: usize = 0x740b668;
    pub const AndroidNetworkType: usize = 0x7424100;
    pub const AndroidScreenDensity: usize = 0x7398278;
    pub const AndroidWidgetData: usize = 0x741a3b0;
    pub const AnimatedImage: usize = 0x73a49b0;
    pub const AnimatingEverythingLog: usize = 0x739f428;
    pub const AnimationClipProvider: usize = 0x739fcd8;
    pub const AnimationGraphSA: usize = 0x739fe50;
    pub const AnimationStreamTrackTrace: usize = 0x73a03f0;
    pub const AppArchExperimentHelper: usize = 0x7403ae0;
    pub const AppBridge: usize = 0x7403be0;
    pub const AppConfiguration: usize = 0x73c5700;
    pub const AppLifecycleManager: usize = 0x740c228;
    pub const AppMemUsageStatus: usize = 0x7409ae0;
    pub const AppPlatformQoSEmergency: usize = 0x740c2b0;
    pub const AppShellReporter: usize = 0x73cfc60;
    pub const AppTracing: usize = 0x73793e0;
    pub const AppUpdate: usize = 0x73cc730;
    pub const AppendOnlyBuffer: usize = 0x7420698;
    pub const ApplicationFrameRate: usize = 0x74206f0;
    pub const AssetCounter: usize = 0x73e5c00;
    pub const AssetDeliveryProxy: usize = 0x7419db8;
    pub const AssetPreloading: usize = 0x73d29b0;
    pub const AssetProvider: usize = 0x739d688;
    pub const AssetQualityService: usize = 0x73d2108;
    pub const AssetReadLogger: usize = 0x7418fe0;
    pub const AssetReader: usize = 0x7419038;
    pub const AssetReaderAndroidImpl: usize = 0x7418f58;
    pub const AssetRequestTrace: usize = 0x73c5740;
    pub const AssetSaveQueue: usize = 0x73fc5a8;
    pub const AssetSaveQueueProcessorError: usize = 0x7409c60;
    pub const AssetUpdateNotificationSubscriber: usize = 0x73ecee0;
    pub const AssetsManifestManager: usize = 0x7419158;
    pub const AssetsUploadApiFlow: usize = 0x73e1788;
    pub const AsyncCodecTrace: usize = 0x7394740;
    pub const AsyncCodecTraceVerbose: usize = 0x7394750;
    pub const AsyncHttpQueue: usize = 0x73c5858;
    pub const AtomicCacheWrite: usize = 0x7419168;
    pub const Audio: usize = 0x73797a0;
    pub const AudioDeviceInputLog: usize = 0x739d738;
    pub const AudioEmitter: usize = 0x739c2e0;
    pub const AudioFocusManager: usize = 0x740bd80;
    pub const AudioFocusService: usize = 0x740bd70;
    pub const AudioInputProcessorTrace: usize = 0x73a5640;
    pub const AudioListener: usize = 0x739c3d8;
    pub const AudioSpeechToTextLog: usize = 0x739e2b8;
    pub const AudioTextToSpeech: usize = 0x739cda0;
    pub const AudioTrackerWorkerThreadTrace: usize = 0x73a1748;
    pub const AuroraDebugLogs: usize = 0x73d2a80;
    pub const AuroraInputLogging: usize = 0x73d2e10;
    pub const AuroraInstanceDiff: usize = 0x73d2e78;
    pub const AuroraReplication: usize = 0x7414360;
    pub const AuroraRollback: usize = 0x73d2bd8;
    pub const AuroraScript: usize = 0x73bbe70;
    pub const AuroraScriptAPI: usize = 0x73bc428;
    pub const AuroraScriptLOD: usize = 0x73bbe88;
    pub const AuroraScriptRollback: usize = 0x73bbee8;
    pub const AuroraScriptService: usize = 0x73bbef8;
    pub const AutoUpgradeLog: usize = 0x7409e28;
    pub const AvatarAutoSetup: usize = 0x73a2728;
    pub const AvatarChangeTelemetry: usize = 0x73e3f90;
    pub const AvatarChatServiceTrace: usize = 0x73a1ec0;
    pub const AvatarChatSubsessionAnalyticsV3Trace: usize = 0x73a1770;
    pub const AvatarCreation: usize = 0x73a2738;
    pub const AvatarEditorServiceItemDetailsBatching: usize = 0x73a3fb0;
    pub const AvatarJoinMetrics: usize = 0x74135d8;
    pub const AvatarMemoryTracker: usize = 0x73dd990;
    pub const AvatarSettings: usize = 0x73a22a8;
    pub const BackPressureThrottling: usize = 0x7382ca0;
    pub const BackendAdsProviderLog: usize = 0x739ac78;
    pub const BacktraceReporter: usize = 0x73e2cf0;
    pub const BadgeService: usize = 0x73d3c68;
    pub const BandwidthTracker: usize = 0x7420798;
    pub const BandwidthTrackerDetail: usize = 0x74207a8;
    pub const BaseExperienceController: usize = 0x740a148;
    pub const BaseUrlProtocol: usize = 0x7410fa8;
    pub const BaseWrapLogChannel: usize = 0x73a2378;
    pub const BatchAssetApiLog: usize = 0x73c8098;
    pub const BenchmarkCapture: usize = 0x73b5ea0;
    pub const Bootcamp219566Log: usize = 0x73d38f8;
    pub const BootcampCLI206270Log: usize = 0x73d3638;
    pub const BootcampCLI206539Log: usize = 0x73d34c8;
    pub const BootcampCLI206748Log: usize = 0x73d34a0;
    pub const BootcampCLI207330Log: usize = 0x73d3660;
    pub const BootcampCLI208683Log: usize = 0x73d34f0;
    pub const BootcampCLI209433Log: usize = 0x73d36f0;
    pub const BootcampCLI210481Log: usize = 0x73d3718;
    pub const BootcampCLI210493Log: usize = 0x73d3740;
    pub const BootcampCLI210530Log: usize = 0x73d37b8;
    pub const BootcampCLI210582Log: usize = 0x73d3478;
    pub const BootcampCLI211073Log: usize = 0x73d3428;
    pub const BootcampCLI211136Log: usize = 0x73d3790;
    pub const BootcampCLI211276Log: usize = 0x73d37e0;
    pub const BootcampCLI211349Log: usize = 0x73d3768;
    pub const BootcampCLI211424Log: usize = 0x73d36a0;
    pub const BootcampCLI211426Log: usize = 0x73d3808;
    pub const BootcampCLI212185Log: usize = 0x73d3830;
    pub const BootcampCLI212832Log: usize = 0x73d3450;
    pub const BootcampCLI216820Log: usize = 0x73d38a8;
    pub const BootcampCLI217287Log: usize = 0x73d3858;
    pub const BootcampCLI217708Log: usize = 0x73d3880;
    pub const BootcampCLI218059Log: usize = 0x73d38d0;
    pub const BootcampCLI219754Log: usize = 0x73d3920;
    pub const BootcampCLI220390Log: usize = 0x73d3948;
    pub const BootcampCLI220725Log: usize = 0xFFFFFFFFFFFFFFFF;
    pub const BootcampCLI220943Log: usize = 0x73d3970;
    pub const BootcampCLI222132Log: usize = 0x73d3998;
    pub const BootcampCLI225432Log: usize = 0x73d39c0;
    pub const BootcampCLI225882Log: usize = 0xFFFFFFFFFFFFFFFF;
    pub const BootcampCLI226199Log: usize = 0x73d39e8;
    pub const BootcampCLI226375Log: usize = 0x73d3a10;
    pub const BootcampCLI226477Log: usize = 0x73d3a38;
    pub const BootcampCLI227655Log: usize = 0x73d3a60;
    pub const BootcampCLI228759Log: usize = 0x73d3a88;
    pub const BootcampCLI230301Log: usize = 0x73d3ad8;
    pub const BootcampCLI230536Log: usize = 0x73d3ab0;
    pub const BootcampCLI233932Log: usize = 0x73d3b00;
    pub const BootcampCLIDEVOPS9977Log: usize = 0x73d36c8;
    pub const BrowserServiceDiagnose: usize = 0x73cc748;
    pub const BtidUtil: usize = 0x7409e68;
    pub const BufferPool: usize = 0x73d9470;
    pub const BuildBacktraceData: usize = 0x7420980;
    pub const CDEC: usize = 0x73a0a60;
    pub const COMCalls: usize = 0x73e10a8;
    pub const CSG3Details: usize = 0x73fbcd8;
    pub const CSG3Errors: usize = 0x73fbcc8;
    pub const CSGErrors: usize = 0x7419cd8;
    pub const CallAnalytics: usize = 0x73d7928;
    pub const CallLegStatusesParse: usize = 0x740b110;
    pub const CallManager: usize = 0x73d7900;
    pub const Calling: usize = 0x740b088;
    pub const CallingCore: usize = 0x740b020;
    pub const CallingLegClient: usize = 0x740b120;
    pub const CallingManager: usize = 0x740b048;
    pub const CameraTrace: usize = 0x73920f0;
    pub const CaptureEngine: usize = 0x74019a0;
    pub const CaptureService: usize = 0x73c0370;
    pub const CaptureStorage: usize = 0x73e4e68;
    pub const ChangeHistoryPerformance: usize = 0x73cc848;
    pub const ChangeMouseCommand: usize = 0x73d6798;
    pub const ChannelLoadRecord: usize = 0x73aaae8;
    pub const CharacterLoadTime: usize = 0x73e33e0;
    pub const CharacterModelTrackingForJoin: usize = 0x7412180;
    pub const CharacterRepresentation: usize = 0x73e3f80;
    pub const ChatFiltering: usize = 0x73cc9f0;
    pub const ClientMemStatus: usize = 0x74199c0;
    pub const ClientQoS: usize = 0x74199b0;
    pub const ClientRecvFromRaknet: usize = 0x73b31f8;
    pub const ClientRunInfo: usize = 0x7403c80;
    pub const ClientSettings: usize = 0x73e14f0;
    pub const CloseDataModel: usize = 0x73e1340;
    pub const CloudLocalizationTableVerbose: usize = 0x73b2ce0;
    pub const Clouds: usize = 0x73e1228;
    pub const Commerce: usize = 0x73a6f50;
    pub const ComposeDecal: usize = 0x73d2598;
    pub const ConfigService: usize = 0x73c5cd8;
    pub const ConfigureWithoutRun: usize = 0x7415da0;
    pub const ConnectionStatusMonitor: usize = 0x74239d8;
    pub const ConnectivityProtocolCore: usize = 0x7410970;
    pub const ConnectivityV2Core: usize = 0x74288a8;
    pub const ContentProviderRequests: usize = 0x73e1360;
    pub const ContentResidency: usize = 0x73db818;
    pub const ContextInfoMismatch: usize = 0x74205d0;
    pub const Cookie: usize = 0x7419100;
    pub const CookieJar: usize = 0x7419118;
    pub const CookieProtocolCore: usize = 0x7410cc0;
    pub const CoreScripts: usize = 0x73e13d0;
    pub const Crash: usize = 0x7424a50;
    pub const CrashMetricStorage: usize = 0x7395568;
    pub const CrashReportLog: usize = 0x7419f70;
    pub const CrashReporterInit: usize = 0x73e10d8;
    pub const CrashpadHandlerLog: usize = 0x7419138;
    pub const CrashpadInitializationTelemetry: usize = 0x7419148;
    pub const CreateAssetasync: usize = 0x73d23d8;
    pub const CreatorConfigAssetProvider: usize = 0x73c67a8;
    pub const CreatorConfigPlatformProvider: usize = 0x73ecd40;
    pub const CreatorConfigProvider: usize = 0x73c67d0;
    pub const CreatorError: usize = 0x7379428;
    pub const CreatorExperimentationProvider: usize = 0x73c67f8;
    pub const CreatorOutput: usize = 0x7379408;
    pub const CreatorWarning: usize = 0x7379418;
    pub const CrossExperienceContextualizer: usize = 0x7410a50;
    pub const CrossExperienceExecutor: usize = 0x7410a60;
    pub const CrossExperienceFactory: usize = 0x7410a40;
    pub const CrossExperienceVoiceController: usize = 0x7409fe8;
    pub const CsmConnectionManager: usize = 0x73fbf30;
    pub const CursorCache: usize = 0x73e1c40;
    pub const CustomAppEntryPointAutoJoin: usize = 0x740b950;
    pub const CyclicExecutiveThrottling: usize = 0x73a6380;
    pub const CyclicExecutiveTiming: usize = 0x73a6390;
    pub const CyclicExecutiveWorldSteps: usize = 0x740d178;
    pub const DMNotificationMonitor: usize = 0x740b7d8;
    pub const DMRecorderExtractor: usize = 0x73ab408;
    pub const DataModelBindings: usize = 0x7378de8;
    pub const DataModelChangeTracking: usize = 0x7399b38;
    pub const DataModelJobs: usize = 0x73a61a8;
    pub const DataModelNotificationJni: usize = 0x7378c30;
    pub const DataModelPatchAnalytics: usize = 0x7419178;
    pub const DataModelPatchConfig: usize = 0x7419220;
    pub const DataModelPatchConfigCollection: usize = 0x7419298;
    pub const DataModelPatchConfigurer: usize = 0x7419488;
    pub const DataModelPatcher: usize = 0x7419710;
    pub const DataStore: usize = 0x73e4fc0;
    pub const DataStoreBudget: usize = 0x73e5680;
    pub const DebugDurationLogging: usize = 0x73e2958;
    pub const DebugEnableStreamOutToDiskLog: usize = 0x7416958;
    pub const DebugHttpTrace: usize = 0x7382a90;
    pub const DebugLayoutNode: usize = 0x73c0570;
    pub const DebugNetworkBandwidthAudit: usize = 0x7413bb0;
    pub const DebugQuadTreeLogging2: usize = 0x73c0b18;
    pub const DebugWebSocketTrace: usize = 0x7382dd0;
    pub const DeeplinkIntentContext: usize = 0x741a570;
    pub const DefaultAppRatingPromptProtocol: usize = 0x741a4e0;
    pub const DefaultMediaPickerProtocol: usize = 0x741a0a8;
    pub const DeferredAssetManager: usize = 0x740c320;
    pub const DeferredRbxmJoin: usize = 0x740b680;
    pub const DeferredVoxelUpdates: usize = 0x740c6a8;
    pub const DesignFoundationsCore: usize = 0x74288d8;
    pub const DesignFoundationsService: usize = 0x7410a30;
    pub const DeveloperSubscriptionProductInfo: usize = 0x73a8210;
    pub const DeviceDisplayHandler: usize = 0x7428910;
    pub const DeviceLost: usize = 0x73e1168;
    pub const DeviceRecovery: usize = 0x73989a0;
    pub const DigitalSignatureBinary: usize = 0x73fc618;
    pub const DisableInvalidateOnUnbind: usize = 0x73e1318;
    pub const DisplayWakeLock: usize = 0x73ed460;
    pub const DisplayWakeLockGuard: usize = 0x7398870;
    pub const DistanceMetricP1: usize = 0x73e1450;
    pub const DomainAllowListChecker: usize = 0x7409f00;
    pub const DragDetectorLog: usize = 0x73b5248;
    pub const DragProfile: usize = 0x73e1138;
    pub const DynFloodChecker: usize = 0x73cd6e8;
    pub const DynamicFastVariableReloader: usize = 0x73c6a20;
    pub const DynamicTranslation: usize = 0x73b4da0;
    pub const EditableServiceLog: usize = 0x73cd488;
    pub const EngineContextDataModelMismatch: usize = 0x73a64f8;
    pub const Error: usize = 0x7424a30;
    pub const ErrorReporterImpl: usize = 0x741a518;
    pub const EventBroadcast: usize = 0x73c75d0;
    pub const EventStreamImGui: usize = 0x73793a0;
    pub const ExampleProtocolCore: usize = 0x7410b38;
    pub const ExampleV2Handler: usize = 0x7410b48;
    pub const ExperienceActionObservable: usize = 0x740a160;
    pub const ExperienceAuthService: usize = 0x73cd540;
    pub const ExperienceContextHolder: usize = 0x7409f60;
    pub const ExperienceCoordinator: usize = 0x740b690;
    pub const ExperienceFactory: usize = 0x740b6a0;
    pub const ExperienceService: usize = 0x7410ee0;
    pub const ExperienceStateCaptureController: usize = 0x740b548;
    pub const ExperienceStateCaptureServiceTraceDebug: usize = 0x73aae68;
    pub const ExperienceStateCaptureServiceVerboseDebug: usize = 0x73aae58;
    pub const ExperienceStateDeltasVerboseDebug: usize = 0x73aadd0;
    pub const ExperienceStateDeltasVerboseErrors: usize = 0x73aadc0;
    pub const ExperienceStateRecording: usize = 0x73ab228;
    pub const ExperimentationProtocolCore: usize = 0x7410f68;
    pub const ExtractPackageDefinition: usize = 0x73cfd78;
    pub const FMOD: usize = 0x7379cc0;
    pub const FRM: usize = 0x73e1178;
    pub const FaceAnimatorTelemetryTrace: usize = 0x73a1708;
    pub const FaceAnimatorThreadingTrace: usize = 0x73a16f0;
    pub const FaceAnimatorTrace: usize = 0x73a16e0;
    pub const FaceChatDebugTrace: usize = 0x739efe0;
    pub const FaceControls: usize = 0x73a2368;
    pub const FacialAgeEstimationProtocol: usize = 0x741a078;
    pub const FacialAgeEstimationService: usize = 0x73cd630;
    pub const FacialAnimationStreamingServiceV2Verbose: usize = 0x73abb70;
    pub const FastClusterTrace: usize = 0x73d94b8;
    pub const FastLogValueChanged: usize = 0x74242a8;
    pub const FeatureRestrictionManager: usize = 0x73cd658;
    pub const FileCulling: usize = 0x7420848;
    pub const FileMeshDataChunkReaderLogChannel: usize = 0x73a25c0;
    pub const FileMeshDataValidatorLogChannel: usize = 0x73a2598;
    pub const FilePickerCore: usize = 0x74289e8;
    pub const FilterAndTranslateChatMessage: usize = 0x73ccdd0;
    pub const FlagCache: usize = 0x73aabd0;
    pub const FontProviderTimings: usize = 0x741b148;
    pub const FontSubsystem: usize = 0x73c1bb8;
    pub const FriendServiceCache: usize = 0x73cd7e8;
    pub const FriendServiceCallbacks: usize = 0x73cd808;
    pub const FriendServiceLocalRequests: usize = 0x73cd818;
    pub const FriendServiceWebRequests: usize = 0x73cd7f8;
    pub const FriendsCallingExperienceController: usize = 0x740b6b0;
    pub const FriendsCallingModule: usize = 0x7402e10;
    pub const FullRenderObjects: usize = 0x73e1298;
    pub const FullWindowMessages: usize = 0x73e10b8;
    pub const GameExplorer: usize = 0x73e10e8;
    pub const GameJoinLoadTime: usize = 0x7413300;
    pub const GameJoinUtil: usize = 0x740a558;
    pub const GameJoinV2: usize = 0xFFFFFFFFFFFFFFFF;
    pub const GamePassFreeTrial: usize = 0x73a7850;
    pub const GamePassPrefetchOnGameJoin: usize = 0x73a73e0;
    pub const GamePassPurchase: usize = 0x73a7d70;
    pub const GamePassStudioOwnershipCacheFix: usize = 0x73a7420;
    pub const GamepadService: usize = 0x73e18b8;
    pub const GenerationService: usize = 0x73b2750;
    pub const GetBundleDetailsBatching: usize = 0x73d28b0;
    pub const GetLatestAssetVersionErrors: usize = 0x73d4448;
    pub const GetUsersPriceLevels: usize = 0x73a7728;
    pub const GfxClusters: usize = 0x73e12c8;
    pub const GfxClustersFull: usize = 0x73e12d8;
    pub const GlyphProviderCreation: usize = 0x741b128;
    pub const GlyphProviderCreationModernLogVersion: usize = 0x741b138;
    pub const GlyphRenderer: usize = 0x73d9268;
    pub const GmaEligibiltyResponse: usize = 0x739ad68;
    pub const GongService: usize = 0x73e0e28;
    pub const GoogleAnalyticsTracking: usize = 0x73c8300;
    pub const GpuGeometryManager: usize = 0x73d8bc0;
    pub const Graphics: usize = 0x7398b60;
    pub const GraphicsTextureReductionOpenGL: usize = 0x7398eb8;
    pub const GraphicsTextureReductionVulkan: usize = 0x741ae88;
    pub const GuiClassUsageAnalytics: usize = 0x73c0df8;
    pub const GuiTargetLifetime: usize = 0x73e1148;
    pub const H3Connection: usize = 0x7397cc0;
    pub const HSRLogChannel: usize = 0x73a5aa0;
    pub const HangDetection: usize = 0x7424a60;
    pub const HangDetectionJob: usize = 0x74208a8;
    pub const HangMonitor: usize = 0x741a040;
    pub const HardwareMouse: usize = 0x73e1118;
    pub const HeartBeatFailure: usize = 0x73d4e00;
    pub const HeatmapBackendClient: usize = 0x73e17e8;
    pub const HeatmapQueryService: usize = 0x73e17d0;
    pub const HeatmapService: usize = 0x73e0e68;
    pub const HitchRateLog: usize = 0x7395e80;
    pub const HttpCache: usize = 0x737e530;
    pub const HttpCacheTrace: usize = 0x737e540;
    pub const HttpClientStatsReporterTrace: usize = 0x73c7838;
    pub const HttpCookieProtocol: usize = 0x73829c0;
    pub const HttpOpenTelemetryTracing: usize = 0x740e8e0;
    pub const HttpPointReporterTrace: usize = 0x73c7a10;
    pub const HttpRbxApiBudget: usize = 0x73e2268;
    pub const HttpRetryOverrides: usize = 0x7382be0;
    pub const HttpService: usize = 0x73e2628;
    pub const HttpServiceOpenCloud: usize = 0x73e2618;
    pub const HttpTrace: usize = 0x737ecf0;
    pub const HttpTraceError: usize = 0x737ecb8;
    pub const HttpTraceLight: usize = 0x737ed00;
    pub const HttpTraceNew: usize = 0x737ece0;
    pub const HugeHugePersistentLog: usize = 0x7417e58;
    pub const HumanoidFloorProcess: usize = 0x73a1620;
    pub const HumanoidPlatformsLog: usize = 0x740cc40;
    pub const ISRIncomingOutgoingAttributes: usize = 0x73dd348;
    pub const ISRIncomingOutgoingProps: usize = 0x7414f48;
    pub const ISRTimestampOffsets: usize = 0x73dd200;
    pub const ISteppedLifetime: usize = 0x7424a70;
    pub const IXPService: usize = 0x73cf350;
    pub const IdempotentDevProductPurchasing: usize = 0x73a7a70;
    pub const ImageCaptureAnalytics: usize = 0x73fcaa0;
    pub const ImmersiveBrandedAdsClientImpl: usize = 0x739add8;
    pub const ImmersiveBrandedAdsHttp: usize = 0x739ae50;
    pub const ImmersiveBrandedAdsServer: usize = 0x739aec0;
    pub const InExperienceAvatarCreation: usize = 0x73a2718;
    pub const InExperienceCreation: usize = 0x73d22c0;
    pub const IncomingDataLog: usize = 0x740cc20;
    pub const InferredCrash: usize = 0x7420b70;
    pub const InferredCrashBacktraceReportLog: usize = 0x740a678;
    pub const InferredHangTracker: usize = 0x741a058;
    pub const InfluxDbLog: usize = 0x7420450;
    pub const InfluxTrace: usize = 0x7420460;
    pub const Input: usize = 0xFFFFFFFFFFFFFFFF;
    pub const InputRecorder: usize = 0x73ab320;
    pub const InstancePool: usize = 0x739a0c0;
    pub const InstanceStitchingLog: usize = 0x73d2b80;
    pub const InstanceTreeManipulation: usize = 0x7398fe8;
    pub const IntegrityCheckedProcessor: usize = 0x73b2db0;
    pub const InteractionGroup: usize = 0x739c398;
    pub const InternalMessagingService: usize = 0x73cf388;
    pub const InternalMessagingServiceVerifier: usize = 0x73ef350;
    pub const IxpController: usize = 0x73ca750;
    pub const IxpFlagLinkedExperimentRegister: usize = 0x7410f78;
    pub const IxpLayers: usize = 0x740a9d8;
    pub const IxpParsingWarning: usize = 0x74242e8;
    pub const IxpStorageManager: usize = 0x7409b08;
    pub const JNIAppBridge: usize = 0x7378c80;
    pub const JNINativeHelper: usize = 0x7378dd8;
    pub const JNIReporting: usize = 0x7378db8;
    pub const JoinApiClient: usize = 0x73d4270;
    pub const JoinDataRxStats: usize = 0x7411670;
    pub const JoinInstanceTypeBreakdown: usize = 0x7411698;
    pub const JoinSendExtraItemCount: usize = 0x73e1440;
    pub const JoinTimeLog: usize = 0x7413648;
    pub const JointInstanceLifetime: usize = 0x73e1248;
    pub const JointLifetime: usize = 0x73e1268;
    pub const JsonRpc: usize = 0x73ca828;
    pub const JsonRpcVerbose: usize = 0x73ca838;
    pub const KeyRing: usize = 0x73b4368;
    pub const KeyRingUpdate: usize = 0x73b4378;
    pub const LBFGS: usize = 0x73a6180;
    pub const LargeReplicatorTrace: usize = 0x73dd680;
    pub const LayeredClothingWrapDeformedBundleId: usize = 0x73a47f8;
    pub const LayoutErrors: usize = 0x73c2438;
    pub const LegacyLock: usize = 0x73e1350;
    pub const LibWebrtcImpl: usize = 0x741fb20;
    pub const LinkingProtocolCore: usize = 0x741a580;
    pub const LmsClient: usize = 0x73c8388;
    pub const LoadSettingsZstdDictionary: usize = 0x73aaaf8;
    pub const LoadTesting: usize = 0x73a6fb0;
    pub const LocalStorage: usize = 0x7420bb8;
    pub const LocalStorageHandler: usize = 0x741a088;
    pub const LocaleIdVerbose: usize = 0x73b2e20;
    pub const LocalizationServiceVerbose: usize = 0x73b31a8;
    pub const LogFileSyncItem: usize = 0x7419de0;
    pub const LogOnDMSetShuttingDown: usize = 0x73a6630;
    pub const LogReporter: usize = 0x73e2c98;
    pub const LogStepTimeAndNetworkUsage: usize = 0x73a63a0;
    pub const LoggingProtocolCore: usize = 0x7411050;
    pub const LoomTrackerEngineTrace: usize = 0x73a5690;
    pub const LowMemoryWarning: usize = 0x740a920;
    pub const LuaAppExperienceController: usize = 0x740a700;
    pub const LuaBridge: usize = 0x73bc4b8;
    pub const LuaHangedScript: usize = 0x73bda50;
    pub const LuaMemoryPool: usize = 0x73e13e0;
    pub const LuauGcFixpoint: usize = 0x73bc4e0;
    pub const LuauRuntimeCodegen: usize = 0x73bc6c8;
    pub const MLPostProcess: usize = 0x73b5400;
    pub const MLService: usize = 0x73b5390;
    pub const MachineIdUploader: usize = 0x73e14c0;
    pub const Macroprofile: usize = 0x74234d8;
    pub const MarketplacePurchasePayload: usize = 0x73a70d8;
    pub const MarketplaceRecommendationsApi: usize = 0x73a79f8;
    pub const MarketplaceShopApi: usize = 0x73a7e80;
    pub const MarshalFutureResultToDmThread: usize = 0x739af60;
    pub const MatchmakingService: usize = 0x73f0040;
    pub const MaxJoinDataSizeKB: usize = 0x73e1470;
    pub const MediaCodecDriver: usize = 0x7402390;
    pub const MegaClusterInit: usize = 0x73e12e8;
    pub const MegaClusterNetwork: usize = 0x73e12f8;
    pub const MegaClusterNetworkInit: usize = 0x73e1308;
    pub const MegaReplicatorConnData: usize = 0x7412158;
    pub const MegaReplicatorLogDisconnectCleanUpLog: usize = 0x7412148;
    pub const MemoryHeapWalk: usize = 0x74244b0;
    pub const MemoryLifetime: usize = 0x74243e0;
    pub const MemoryPrioritization: usize = 0x7420f70;
    pub const MemoryReclamationTestV2: usize = 0x7397ff8;
    pub const MemoryStore: usize = 0x73e57d8;
    pub const MemoryStoreService: usize = 0x73cf418;
    pub const MeshCompressionLog: usize = 0x73a2600;
    pub const MeshLODDetails: usize = 0x73a5b88;
    pub const MeshSimplificationStats: usize = 0x73a5cb8;
    pub const MessageBus: usize = 0x73c55f8;
    pub const MessagingService: usize = 0x73cf578;
    pub const Mimalloc: usize = 0x7424958;
    pub const MissingDataPing: usize = 0x7414028;
    pub const ModelBundleTrace: usize = 0x73b52e8;
    pub const ModelCompleteClient: usize = 0x7412080;
    pub const ModelCompleteServer: usize = 0x7412070;
    pub const ModelDeliveryTrace: usize = 0x73b5278;
    pub const ModelLod: usize = 0x73dcf58;
    pub const ModelLodDetailed: usize = 0x73d9b48;
    pub const ModelSkinningTransformsView: usize = 0x73d4968;
    pub const ModelTranscoder: usize = 0x73fc3f0;
    pub const ModerationService: usize = 0x73cf6b8;
    pub const MomentsService: usize = 0x73c1560;
    pub const MouseCommand: usize = 0x73e1370;
    pub const MouseCommandLifetime: usize = 0x73e1158;
    pub const MultiFilterWarning: usize = 0x74242c8;
    pub const MutexLifetime: usize = 0x7424a80;
    pub const NCNNBackendTrace: usize = 0x73b53c0;
    pub const NPCQuery: usize = 0x73b5350;
    pub const NativeAdsCore: usize = 0x741a0b8;
    pub const NativeAllocationProfiler: usize = 0x74241a8;
    pub const NativeDM: usize = 0x7378e28;
    pub const NativeEngine: usize = 0x7378e80;
    pub const NativeInput: usize = 0x7378ea8;
    pub const NativeMain: usize = 0x7378eb8;
    pub const NativeStartPage: usize = 0x73e10f8;
    pub const Navigation: usize = 0x73b5d98;
    pub const NavigationDetail: usize = 0x73b5ab8;
    pub const NavigationHang: usize = 0x73b5a18;
    pub const Network: usize = 0x73b4048;
    pub const NetworkAudit: usize = 0x737ed20;
    pub const NetworkBandwidthManagerTrace: usize = 0x7412800;
    pub const NetworkCache: usize = 0x73e1400;
    pub const NetworkClient: usize = 0x7411428;
    pub const NetworkCluster: usize = 0x7414fe8;
    pub const NetworkDataAssertData: usize = 0x73cd3f8;
    pub const NetworkDetailed: usize = 0x73b3c20;
    pub const NetworkEmulationUdpSocket: usize = 0x7396930;
    pub const NetworkEmulationUpdater: usize = 0x7412d58;
    pub const NetworkInstances: usize = 0x73e1420;
    pub const NetworkItemQueueDtor: usize = 0x7411ff0;
    pub const NetworkIxp: usize = 0x73b3268;
    pub const NetworkJDIImpact: usize = 0x74142d8;
    pub const NetworkJoin: usize = 0x73e1480;
    pub const NetworkJoinDetails: usize = 0x73e1490;
    pub const NetworkOwnershipErrors: usize = 0x73fa6b0;
    pub const NetworkPacketsReceive: usize = 0x7413be0;
    pub const NetworkPauseLogging: usize = 0x73e3990;
    pub const NetworkProfilerChannel: usize = 0x73b4550;
    pub const NetworkReadItem: usize = 0x73e1430;
    pub const NetworkSenderStallTracking: usize = 0x7413858;
    pub const NetworkServer: usize = 0x74157d8;
    pub const NetworkSharedQueue: usize = 0x7412600;
    pub const NetworkSharedQueueCleanup: usize = 0x7412090;
    pub const NetworkSocketReceiveError: usize = 0x73b3c40;
    pub const NetworkSocketSendError: usize = 0x73b3c30;
    pub const NetworkStatsReport: usize = 0x7414f20;
    pub const NetworkStepsMultipliers: usize = 0x7415070;
    pub const NetworkStreaming: usize = 0x7416d80;
    pub const NetworkStreamingExpandedShapeQuery: usize = 0x7417788;
    pub const NetworkSyncMemoryUsage: usize = 0x74122c0;
    pub const NetworkTrace: usize = 0x73b3a20;
    pub const NewNetworkPhysicsLog: usize = 0x740cc30;
    pub const NotificationLogs: usize = 0x73c10a0;
    pub const NotificationService: usize = 0x73cfc70;
    pub const OpaqueContentUpload: usize = 0x7409c38;
    pub const OpenCloudService: usize = 0x73f0830;
    pub const Output: usize = 0x7424a20;
    pub const PPJProgressHalt: usize = 0x74137e8;
    pub const Package: usize = 0x73e3140;
    pub const PackageLink: usize = 0x73e2f20;
    pub const PackageManager: usize = 0x73e3250;
    pub const PackageUtilities: usize = 0x73c7ec8;
    pub const PageMilestoneRegistry: usize = 0x73aba10;
    pub const ParameterizeHandler: usize = 0x73b4878;
    pub const PartInstanceLifetime: usize = 0x73e1238;
    pub const PartStreamingRequests: usize = 0x74118d0;
    pub const PathfindingDetail: usize = 0x73b5e38;
    pub const PathfindingPerf: usize = 0x73b5e48;
    pub const PaymentsProtocol: usize = 0x741a968;
    pub const PaymentsProtocolImpl: usize = 0x741a998;
    pub const PaymentsProtocolInternal: usize = 0x741a978;
    pub const PaymentsProtocolUtil: usize = 0x741a988;
    pub const PaymentsProtocolV2: usize = 0x741a9e8;
    pub const PaymentsProtocolV2Impl: usize = 0x741a9c0;
    pub const PeerMonotonicClock: usize = 0x73d6bb8;
    pub const PercentileReportStats: usize = 0x74231f0;
    pub const PercentileReportverbose: usize = 0x7423200;
    pub const PerformanceControlDisplayRefreshRate: usize = 0x7378f20;
    pub const PerformanceControlHarmonyComputeCoordinator: usize = 0x7395a68;
    pub const PerformanceControlIXP: usize = 0x740aba8;
    pub const PerformanceControlMemoryBudget: usize = 0x7395d68;
    pub const PerformanceControlService: usize = 0x740c0a0;
    pub const PerformanceControlThermalThrottle: usize = 0x7395330;
    pub const PerformanceControlUtil: usize = 0x740ab08;
    pub const PerformanceTelemetry: usize = 0x73be2e0;
    pub const Permissions: usize = 0x739e890;
    pub const Photo2Avatar: usize = 0x73a29b8;
    pub const PhysicalConfigDataMigration: usize = 0x73faf00;
    pub const Physics: usize = 0x73a0bb0;
    pub const PhysicsImprovedCyclicExecutiveThrottleData: usize = 0x740d298;
    pub const PhysicsMeshCompression: usize = 0x73a0b18;
    pub const PhysicsNetwork: usize = 0x7413020;
    pub const PhysicsStepsPerSecond: usize = 0x73d4e10;
    pub const PinShortcutCore: usize = 0x741a1b8;
    pub const PinShortcutService: usize = 0x7410a70;
    pub const PioneerConfig: usize = 0x7379440;
    pub const PlaceAssetIdsService: usize = 0x73e0f08;
    pub const Player: usize = 0x73e13f0;
    pub const PlayerCharacterLoadingLog: usize = 0x73e4110;
    pub const PlayerConfigurer: usize = 0x7413580;
    pub const PlayerData: usize = 0x73c7f28;
    pub const PlayerDeviceTrust: usize = 0x73e40e0;
    pub const PlayerFeedbackPromptLog: usize = 0x73d5560;
    pub const PlayerGui: usize = 0x73c1650;
    pub const PlayerHydrationService: usize = 0x73e0fc0;
    pub const PlayerLocaleIdVerbose: usize = 0x73e3aa8;
    pub const PlayerScripts: usize = 0x73e4a60;
    pub const PlayerShutdownLuaTimeoutSeconds: usize = 0x73e1500;
    pub const PlayerViewServiceTrace: usize = 0x73e8110;
    pub const PluginActivation: usize = 0x73be1a0;
    pub const PluginLoadingEnhanced: usize = 0x73be190;
    pub const PluginTesting: usize = 0x73be1b0;
    pub const PolicyService: usize = 0x73b4888;
    pub const PopLatencyService: usize = 0x73b6060;
    pub const PostUploader: usize = 0x73c24e0;
    pub const PowerTraceModule: usize = 0x7419e68;
    pub const PowerTraceSessionObserver: usize = 0x740b988;
    pub const PrefetchProtocol: usize = 0x73e28a0;
    pub const PreloadLinkedScriptsTiming: usize = 0x73bc598;
    pub const Preloaded: usize = 0x73fbe08;
    pub const PreloadedCacheManager: usize = 0x73fbec8;
    pub const PreloadedCacheVerifier: usize = 0x73fbed8;
    pub const PreloadedRbxmSerializer: usize = 0x73fbef0;
    pub const PresetChatManager: usize = 0x73be458;
    pub const PrimalObjective: usize = 0xFFFFFFFFFFFFFFFF;
    pub const PrimitiveLifetime: usize = 0x73e1258;
    pub const PrimitiveMidPhaseExtentsMap: usize = 0x740c4b0;
    pub const ProductInfoBatching: usize = 0x73a7628;
    pub const ProfileTelemetry: usize = 0x7423728;
    pub const PropertySet: usize = 0x73c8238;
    pub const PushPixels: usize = 0x73e11f8;
    pub const QML: usize = 0x73e1108;
    pub const QueueService: usize = 0x73f2438;
    pub const R15Character: usize = 0x73fa640;
    pub const RBXAssert: usize = 0x7424980;
    pub const RCCLoadInternalModuleInfo: usize = 0x73bd070;
    pub const RCCNetLatency: usize = 0x7418d60;
    pub const RM3Tier0ConfigRefreshLogs: usize = 0x73b6a00;
    pub const RM3Tier0VisualFilterMonitoringLogs: usize = 0x73b67c8;
    pub const RTAnimationTrackerTrace: usize = 0x73a5630;
    pub const RVideoBufferPool: usize = 0x7394b98;
    pub const RVideoMemLogging: usize = 0x7392190;
    pub const RVideoTrace: usize = 0x7392170;
    pub const RVideoWarning: usize = 0x7392180;
    pub const RakNetConnectTrace: usize = 0x73b3220;
    pub const RakNetMissingPingPong: usize = 0x73b39b8;
    pub const RakNetPktTrace: usize = 0x73b3a30;
    pub const RakNetStoppedProduction: usize = 0x73b3870;
    pub const RaknetDeferredQueue: usize = 0x73b3248;
    pub const RaknetJoinOrDisconnectRequest: usize = 0x73b3258;
    pub const RbxFiberSpanProcessor: usize = 0x740e918;
    pub const RbxMegaClusterInit: usize = 0x73e12b8;
    pub const RbxMegaClustersUpdate: usize = 0x73e12a8;
    pub const RbxNNTensorTrace: usize = 0x73b53d0;
    pub const RbxOtlpHttpExporter: usize = 0x740e958;
    pub const RbxStorage: usize = 0x737f2d0;
    pub const RbxTelemetryBatch: usize = 0x738a9c0;
    pub const RbxTransportChannelTracker: usize = 0x7397bc8;
    pub const RbxTransportClientLog: usize = 0x7418510;
    pub const RbxTransportConnectionMigration: usize = 0x7396420;
    pub const RbxTransportControlNetStreams: usize = 0x7397b70;
    pub const RbxTransportDummyClient: usize = 0x7418340;
    pub const RbxTransportDummyServer: usize = 0x7418470;
    pub const RbxTransportEndpointAddr: usize = 0x7396270;
    pub const RbxTransportHttpH3Listener: usize = 0x7397e70;
    pub const RbxTransportIntegration: usize = 0x73dd0b8;
    pub const RbxTransportIoLibContext: usize = 0x7396850;
    pub const RbxTransportNgtcp2: usize = 0x7396410;
    pub const RbxTransportQuicConnection: usize = 0x7396400;
    pub const RbxTransportQuicPacker: usize = 0x7396968;
    pub const RbxTransportQuicPacketSender: usize = 0x7397450;
    pub const RbxTransportQuicServerSocket: usize = 0x7396780;
    pub const RbxTransportQuicSocket: usize = 0x7396a20;
    pub const RbxTransportRbxTransportServer: usize = 0x7418628;
    pub const RbxTransportRecvThreadOverload: usize = 0x7397478;
    pub const RbxTransportRnaConnectionMigration: usize = 0x7397c80;
    pub const RbxTransportRnaExp: usize = 0x7395fd0;
    pub const RbxTransportRnaExpAppListener: usize = 0x7397ec8;
    pub const RbxTransportRnaExpConnection: usize = 0x7397850;
    pub const RbxTransportRnaExpListener: usize = 0x7396028;
    pub const RbxTransportRnaExpSlot: usize = 0x7397e08;
    pub const RbxTransportRnaPrefixProcessor: usize = 0x7396218;
    pub const RbxTransportStunPopProbe: usize = 0x73b60b0;
    pub const RbxTransportSysPoller: usize = 0x73968b0;
    pub const RbxTransportSysSocket: usize = 0x7396908;
    pub const RbxTransportTimepointTracker: usize = 0x7397b00;
    pub const RbxTransportTls: usize = 0x73967d8;
    pub const RbxmFileManager: usize = 0x7419800;
    pub const RccRealtimeRelay: usize = 0x73fbfa8;
    pub const RccSoundLength: usize = 0x739cd90;
    pub const RealtimeCoreNotification: usize = 0x73fc0c8;
    pub const RealtimeMedia: usize = 0x73fcc30;
    pub const RealtimeMediaTelemetry: usize = 0x73fce08;
    pub const RealtimeProtocol: usize = 0x741a9f8;
    pub const RealtimeReliabilityMeasurement: usize = 0x73fc1c8;
    pub const RecommendationSystem: usize = 0x74184e0;
    pub const ReconcileChatAccess: usize = 0x73cca00;
    pub const ReduceMeshDebugLog: usize = 0x73a6158;
    pub const RegisterBacktraceReporterCallback: usize = 0x740a608;
    pub const ReliabilityLayerLog: usize = 0x73b3d10;
    pub const RemoteAnimationStreamSourceTrace: usize = 0x73a03e0;
    pub const RemoteDebuggerServer: usize = 0x73bc9c0;
    pub const RenderAdvSkyGroup: usize = 0x73da100;
    pub const RenderBreakdown: usize = 0x73e1278;
    pub const RenderBreakdownDetails: usize = 0x73e1288;
    pub const RenderDoc: usize = 0x73da048;
    pub const RenderEnvMapPBR: usize = 0x73d8ef8;
    pub const RenderFastCluster: usize = 0x73d8b00;
    pub const RenderInstanceGlob: usize = 0x73d92f0;
    pub const RenderInstancedCluster2: usize = 0x73d8d38;
    pub const RenderLightGrid: usize = 0x73dc8e0;
    pub const RenderLightGridAgeProportion: usize = 0x73dc8f0;
    pub const RenderMeshManager: usize = 0x73d9920;
    pub const RenderPipeline: usize = 0x73dccd0;
    pub const RenderStatsOnLogs: usize = 0x73e1208;
    pub const RenderTest: usize = 0x73da008;
    pub const RenderTextureCompositor: usize = 0x73db730;
    pub const RenderTextureCompositorBudget: usize = 0x73db740;
    pub const ReplicationDataCacheLifetime: usize = 0x7412060;
    pub const ReplicationDataCaching: usize = 0x73e14a0;
    pub const ReplicationDataLifetime: usize = 0x73e1410;
    pub const ReplicationJoinBatchLog: usize = 0x74121f0;
    pub const ReplicatorCloseStatsTrace: usize = 0x7414b08;
    pub const ReplicatorPropertyCoalescing: usize = 0x7413bd0;
    pub const ReportFeOnStartup: usize = 0x74157c8;
    pub const RequestWrapper: usize = 0x740abe8;
    pub const ResetFilters: usize = 0x74242b8;
    pub const ResponsiveUnit: usize = 0x73c1218;
    pub const RewardedVideo: usize = 0x739a938;
    pub const RobloxInputGesture: usize = 0x740ac28;
    pub const RobloxLuaOTA: usize = 0x73c5730;
    pub const RobloxTelemetry: usize = 0x7386970;
    pub const RobloxTelemetryFactory: usize = 0x7423950;
    pub const RobloxWndInit: usize = 0x73e10c8;
    pub const RobuxTransferEligibility: usize = 0x73a7e58;
    pub const RobuxTransfers: usize = 0x73a70c8;
    pub const RolloutWarning: usize = 0x74242f8;
    pub const RomarkScreenshot: usize = 0x74235f8;
    pub const RtMessagingTrace: usize = 0x73a16a8;
    pub const RtcIoDefaultInterface: usize = 0x7397e60;
    pub const RuntimeContentLog: usize = 0x73d5348;
    pub const RuntimeInjector: usize = 0x7409be0;
    pub const Rupp: usize = 0x73b33b0;
    pub const RuppTokenClientLog2: usize = 0x7396328;
    pub const RuppTokenLog: usize = 0x73963c8;
    pub const RvCaptureExternal: usize = 0x73920b0;
    pub const SQLite: usize = 0x737f618;
    pub const SSAO: usize = 0x73e11e8;
    pub const SafeAreaInsetChanges: usize = 0x73c0f88;
    pub const Safety: usize = 0x73e14d0;
    pub const SafetyLogs: usize = 0x73b6b48;
    pub const ScopedConnection: usize = 0x7424b28;
    pub const ScreenProtocolCore: usize = 0x73c5658;
    pub const ScreenTime: usize = 0x740adc8;
    pub const ScriptContext: usize = 0x73e13a0;
    pub const ScriptContextAdd: usize = 0x73e1380;
    pub const ScriptContextClose: usize = 0x73e13b0;
    pub const ScriptContextRemove: usize = 0x73e1390;
    pub const ScriptPrint: usize = 0x73e14e0;
    pub const Serialization: usize = 0x73d4b48;
    pub const SerializationTrace: usize = 0x73b52f8;
    pub const Serializer: usize = 0x73fc808;
    pub const ServeAdResponseDebug: usize = 0x739b030;
    pub const ServerAuthorityPerPlayerInputLogging: usize = 0x73bdd10;
    pub const ServerRuppGenerator: usize = 0x73963f0;
    pub const SessionAuthObserver: usize = 0x73bf890;
    pub const SessionCrypto: usize = 0x73b39c8;
    pub const SessionIdleController: usize = 0x73bf868;
    pub const SessionL2ValidationHelper: usize = 0x73bf900;
    pub const SessionService: usize = 0x73bf7e0;
    pub const SessionSubscriberEventLog: usize = 0x73bf8d0;
    pub const SessionSystrayObserver: usize = 0x73bf910;
    pub const SessionTransitionFSM: usize = 0x7423b38;
    pub const ShapeFit: usize = 0x73a5b18;
    pub const ShareLinkHandler: usize = 0x741a7c8;
    pub const SharedStringCacheInfo: usize = 0x74162f0;
    pub const SharedStringMmapBytecodeCopies: usize = 0x73fc738;
    pub const ShipsInNightGarbageCollection: usize = 0x7411528;
    pub const SignalRCore: usize = 0x73fc230;
    pub const SignalRCoreError: usize = 0x73fc240;
    pub const SignalRCoreNetworkHandler: usize = 0x73fc220;
    pub const SignalSubserviceLogs: usize = 0x73e4a50;
    pub const SimSolverSnapshotTelemetryTrace: usize = 0x740e4e8;
    pub const SingleSurfaceApp: usize = 0x740b708;
    pub const SkinMorph: usize = 0x73a5b60;
    pub const SkinningSubsets: usize = 0x73a24e0;
    pub const SlimLoader: usize = 0x73cad20;
    pub const SlimPropertySetLog: usize = 0x73d3f20;
    pub const SlimRenderer: usize = 0x73cad00;
    pub const SlimRendererAnimation: usize = 0x73dac80;
    pub const SlimReplicationLog: usize = 0x73cad10;
    pub const SlimServiceLog: usize = 0x73cacf0;
    pub const SlowHttpRequest: usize = 0x73c5868;
    pub const SocialAmpFeatureEvaluationManager: usize = 0x73be940;
    pub const SocialCounterpartyManager: usize = 0x73be758;
    pub const SocialService: usize = 0x73d53e8;
    pub const Sound: usize = 0x7379ce0;
    pub const SoundCheckResult: usize = 0x73798d8;
    pub const SoundTrace: usize = 0x7379cd0;
    pub const SpatialFilterSanity: usize = 0x740cf20;
    pub const SpeechToText: usize = 0x73d08f8;
    pub const SpeechToTextServiceLog: usize = 0x739cd80;
    pub const SseClient: usize = 0x73c6280;
    pub const StagedRolloutParsingWarning: usize = 0x74242d8;
    pub const StartupController: usize = 0x740af70;
    pub const Stats: usize = 0x73d0a90;
    pub const StratusSession: usize = 0x73fd380;
    pub const StratusSessionHistory: usize = 0x7401558;
    pub const StratusWebView: usize = 0x741a250;
    pub const StreamJobLimits: usize = 0x7416e80;
    pub const StreamMRF: usize = 0x74176a0;
    pub const StreamPrefetch: usize = 0x7416bc0;
    pub const StreamingObserverDetailed: usize = 0x7417b80;
    pub const StreamingObserverPrimitiveDetailed: usize = 0x7417ba8;
    pub const StreamingPinLog: usize = 0x7416600;
    pub const StudioPackages: usize = 0x73c7eb8;
    pub const StudioPerformanceMeasurements: usize = 0x7379110;
    pub const StudioTasks: usize = 0x7398680;
    pub const Styling: usize = 0x741af90;
    pub const StylingPropertiesPanel: usize = 0x741b0e0;
    pub const SubscriptionDataParsing: usize = 0x73a80c0;
    pub const SubscriptionMembership: usize = 0x73a77f8;
    pub const SubscriptionPurchase: usize = 0x73a80a0;
    pub const SubscriptionPurchaseCallback: usize = 0x73a80b0;
    pub const SurfaceController: usize = 0x740b998;
    pub const SurfaceControllerDebug: usize = 0x740b9a8;
    pub const SystemDialogHandler: usize = 0x741a208;
    pub const SystemThemeService: usize = 0x741a228;
    pub const TDigest: usize = 0x7423fc8;
    pub const TaskSchedulerInit: usize = 0x7424a90;
    pub const TaskSchedulerRun: usize = 0x7424aa0;
    pub const TeamCreateAutoSave: usize = 0x740e658;
    pub const TeamCreateServerScriptChanges: usize = 0x7413bc0;
    pub const TeamCreateUserSave: usize = 0x73e4830;
    pub const TeamTest: usize = 0x74158c0;
    pub const TelemetryBatchManager: usize = 0x738a9d0;
    pub const TelemetryProtocol: usize = 0x741aa38;
    pub const TelemetryReliabilityCounters: usize = 0x738ab80;
    pub const TelemetryService: usize = 0x7410c80;
    pub const TelemetrySeveritySetting: usize = 0xFFFFFFFFFFFFFFFF;
    pub const TelemetryStorage: usize = 0x738ab90;
    pub const Teleport: usize = 0x73d5ad8;
    pub const TeleportHistoryButtonsLog: usize = 0x73d5c50;
    pub const TerrainCellListener: usize = 0x73d47a8;
    pub const TestCaseAssertions: usize = 0x73d5dd8;
    pub const TestServiceConnectionManager: usize = 0x73d5d78;
    pub const TestServiceLog: usize = 0x73d5cc0;
    pub const TexTraceLog: usize = 0x73db828;
    pub const Text: usize = 0x741b2e8;
    pub const TextChannelWindow: usize = 0x73beb20;
    pub const TextChatFiltering: usize = 0x73beb10;
    pub const TextChatMessagePolicy: usize = 0x73bf950;
    pub const TextChatSummary: usize = 0x73be398;
    pub const TextSafetyAnalyticsSender: usize = 0x73b4db8;
    pub const TextScraper: usize = 0x73b4a98;
    pub const TextToSpeech: usize = 0x73d0c28;
    pub const TextureCageProjection: usize = 0x73a4840;
    pub const TextureManager2: usize = 0x73dbd60;
    pub const TextureManager2Priority: usize = 0x73dbd08;
    pub const TextureManager2ReduceMipsWatch: usize = 0x73db848;
    pub const TextureManager2Residency: usize = 0x73db838;
    pub const TexturePackGenerator: usize = 0x73cffc8;
    pub const TexturePackPropsetUploader: usize = 0x73d07a8;
    pub const ThermalManager: usize = 0x73d86a8;
    pub const ThirdPartyUserService: usize = 0x73e4a28;
    pub const ThumbnailPlayerCharacterLoadingLog: usize = 0x73e4120;
    pub const ThumbnailRender: usize = 0x73e11c8;
    pub const ThumbnailVideoStreamTrace: usize = 0x739b070;
    pub const TombstoneCache: usize = 0x73aad68;
    pub const Tool: usize = 0x73d0d20;
    pub const TouchInputServiceGesture: usize = 0x73e1d00;
    pub const TraceDebugLog: usize = 0x73dd950;
    pub const TrackHttpRequest: usize = 0x737ed10;
    pub const TrackPublishingHashOutput: usize = 0x73a6440;
    pub const TrackerAnimationStreamSourceTrace: usize = 0x73a03b8;
    pub const TrackerLodControllerTrace: usize = 0x73a17c8;
    pub const TrackerStreamAnimationTrace: usize = 0x73a0360;
    pub const Transcoder: usize = 0x73d00e8;
    pub const TransformIdentityFailLog: usize = 0x73a0b28;
    pub const TransitionType: usize = 0x740a338;
    pub const TranslationLocaleIdVerbose: usize = 0x73b4b40;
    pub const TransportParamsParser: usize = 0x74182f8;
    pub const TurnApiClient: usize = 0x73b6088;
    pub const TxBwStatLog: usize = 0x73b3d20;
    pub const UIBackdropEffectsLog: usize = 0x73dda48;
    pub const UIDragDetectorLog: usize = 0x73c0b90;
    pub const UIOcclusionMetrics: usize = 0x73c1418;
    pub const UIRenderTextureFlow: usize = 0x73dc1a0;
    pub const US14116: usize = 0x73e14b0;
    pub const UgcExperienceController: usize = 0x740b400;
    pub const UnexpectedServiceInstanceCountsLog: usize = 0xFFFFFFFFFFFFFFFF;
    pub const UniverseChatChannelMonitorLog: usize = 0x73bf960;
    pub const UniverseChatMessageManager: usize = 0x73be4b0;
    pub const UnreliableItems: usize = 0x7415668;
    pub const UpdateController: usize = 0x74190f0;
    pub const UserController: usize = 0x740b558;
    pub const UserInputProfile: usize = 0x73e1128;
    pub const VCS: usize = 0x73e3008;
    pub const VIPTeleport: usize = 0x73d5b30;
    pub const VR: usize = 0x7398990;
    pub const VRHaptics: usize = 0x73d9c08;
    pub const VRService: usize = 0x73d1120;
    pub const Verbs: usize = 0x73e1098;
    pub const VersionHistory: usize = 0x73d1388;
    pub const Video: usize = 0x73ddc98;
    pub const VideoAdaption: usize = 0x7394c10;
    pub const VideoAnalytics: usize = 0x73ddcf0;
    pub const VideoBaseTrace: usize = 0x7401e70;
    pub const VideoCache: usize = 0x7399e30;
    pub const VideoCapture: usize = 0x73e1088;
    pub const VideoCodec: usize = 0x7394730;
    pub const VideoDeviceInputTrace: usize = 0x7401aa0;
    pub const VideoFeatureControlTrace: usize = 0x7401b28;
    pub const VideoFrame: usize = 0x73e5888;
    pub const VideoFrameTrace: usize = 0x73e5878;
    pub const VideoInputProcessorTrace: usize = 0x73a5650;
    pub const VideoManager: usize = 0x73dc438;
    pub const VideoMemoryPool: usize = 0x7394720;
    pub const VideoMetrics: usize = 0x74015f8;
    pub const VideoPlaybackManagerTrace: usize = 0x7401b40;
    pub const VideoPlayer: usize = 0x7401c88;
    pub const VideoPlaylistSelector: usize = 0x7394d10;
    pub const VideoReadDataDebugSpew: usize = 0x7402028;
    pub const VideoScreenCaptureService: usize = 0x7401dd0;
    pub const VideoSelfTest: usize = 0x74019b8;
    pub const VideoServer: usize = 0x73d1580;
    pub const VideoService: usize = 0x73e5b08;
    pub const VideoServiceClient: usize = 0x7401e60;
    pub const VideoStream: usize = 0x7402008;
    pub const VideoThumbnailGeneratorTrace: usize = 0x7402430;
    pub const VideoTrace: usize = 0x7402018;
    pub const VideoVP9HardwareDecoder: usize = 0x7402038;
    pub const ViewRbxBase: usize = 0x73e11a8;
    pub const ViewRbxInit: usize = 0x73e11b8;
    pub const VisualEngineInit: usize = 0x73e1218;
    pub const VoiceChatControlPlaneTracingLogs: usize = 0x73bfbc8;
    pub const VoiceChatError: usize = 0x741edf0;
    pub const VoiceChatLogs: usize = 0x73bfbb8;
    pub const VoiceChatRequestTrace: usize = 0x741ede0;
    pub const Voxel: usize = 0x74025f0;
    pub const VoxelGridStreaming: usize = 0x7418f10;
    pub const Voxelizer: usize = 0x7402cf8;
    pub const WRR: usize = 0x73dcca8;
    pub const WaitForAll: usize = 0x73a2b68;
    pub const Warning: usize = 0x7424a40;
    pub const WeakThreadRef: usize = 0x73e13c0;
    pub const WebChatFiltering: usize = 0x73cc9e0;
    pub const WebLoginController: usize = 0x7410fd8;
    pub const WebLoginProtocol: usize = 0x7410fb8;
    pub const WebSocketClient: usize = 0x73e2840;
    pub const WebSocketTrace: usize = 0x7382de0;
    pub const WebSocketTraceError: usize = 0x7382dc0;
    pub const WebSocketTraceLight: usize = 0x7382df0;
    pub const WebStreamClient: usize = 0x73e2888;
    pub const WebView: usize = 0x741a290;
    pub const WebViewConfigLogs: usize = 0x741a280;
    pub const WebrtcInput: usize = 0x7398620;
    pub const WidgetData: usize = 0x741a318;
    pub const WildMeshSimplifierLog: usize = 0x73a5d10;
    pub const WindowProtocolCore: usize = 0x73c24f0;
    pub const WindowProtocolService: usize = 0x7410c40;
    pub const WithDataModelContext: usize = 0x73d62d8;
    pub const WorldStepsBehind: usize = 0x740d218;
    pub const WorldStepsBehindG: usize = 0x740d228;
    pub const WrapContentProviderCache: usize = 0x73a4238;
    pub const WrapLogChannel: usize = 0x73a4720;
    pub const WriteOnlyBuffer: usize = 0x7424d38;
    pub const WriteRequestingThreadLog: usize = 0x73a6568;
    pub const ttMetricP1: usize = 0x73e1460;
}
pub mod FunctionDescriptor {
    pub const Function: usize = 0xA8;
}
pub mod Functions {
    pub const FindPartOnRay: usize = 0x5DAFD66;
    pub const FindPartOnRayWithIgnoreList: usize = 0x5DB0078;
    pub const FindPartOnRayWithWhitelist: usize = 0x5DB012A;
    pub const Print: usize = 0x46B614C;
    pub const Raycast: usize = 0x5DB4E70;
    pub const Shapecast: usize = 0x5DB692E;
}
pub mod GuiBase2D {
    pub const AbsolutePosition: usize = 0xf4;
    pub const AbsoluteRotation: usize = 0xd0;
    pub const AbsoluteSize: usize = 0xfc;
}
pub mod GuiObject {
    pub const Active: usize = 0x340;
    pub const AnchorPoint: usize = 0x2f0;
    pub const AutomaticSizeFallback: usize = 0x2f8;
    pub const BackgroundColor3: usize = 0x2d8;
    pub const BackgroundTransparency: usize = 0x2fc;
    pub const BorderColor3: usize = 0x2e4;
    pub const LayoutOrder: usize = 0x314;
    pub const Position: usize = 0x2a8;
    pub const Rotation: usize = 0x32c;
    pub const Size: usize = 0x2c8;
    pub const Visible: usize = 0x345;
    pub const ZIndex: usize = 0x33c;
}
pub mod HandleAdornment {
    pub const CFrame: usize = 0x100;
}
pub mod HopperBin {
    pub const Active: usize = 0x3fc;
    pub const BinType: usize = 0x3f8;
}
pub mod Humanoid {
    pub const AutoJumpEnabled: usize = 0x1bc;
    pub const AutoRotate: usize = 0x1bd;
    pub const AutomaticScalingEnabled: usize = 0x1be;
    pub const BodyPartsCollidableOnDeath: usize = 0x1bf;
    pub const BreakJointsOnDeath: usize = 0x1c0;
    pub const CameraMaxDistance: usize = 0x154;
    pub const CameraMinDistance: usize = 0x158;
    pub const CameraMode: usize = 0x15c;
    pub const CameraOffset: usize = 0x100;
    pub const CollisionType: usize = 0x160;
    pub const DisplayDistanceType: usize = 0x164;
    pub const DisplayName: usize = 0xa0;
    pub const EvaluateStateMachine: usize = 0x1c1;
    pub const FinishedState: usize = 0x1c2;
    pub const Health: usize = 0x174;
    pub const HealthDisplayDistance: usize = 0x16c;
    pub const HipHeight: usize = 0x178;
    pub const HumanoidRootPart: usize = 0x5a0;
    pub const InternalAvatarRulesRootPartSize: usize = 0x10c;
    pub const InternalAvatarRulesRootPartSizeScalesWithBody: usize = 0x1c3;
    pub const InternalBodyScale: usize = 0x118;
    pub const InternalDisplayName: usize = 0xb8;
    pub const InternalHeadScale: usize = 0x180;
    pub const InternalOriginalHipHeight: usize = 0x184;
    pub const Jump: usize = 0x1c4;
    pub const JumpHeight: usize = 0x188;
    pub const JumpPower: usize = 0x18c;
    pub const LeftLeg: usize = 0x490;
    pub const LeftLegR15: usize = 0x500;
    pub const MaxHealth: usize = 0x190;
    pub const MaxSlopeAngle: usize = 0x194;
    pub const MoveDirection: usize = 0x124;
    pub const NameDisplayDistance: usize = 0x198;
    pub const NameOcclusion: usize = 0x19c;
    pub const NetworkHumanoidState: usize = 0x1a0;
    pub const NoFloorTimerState: usize = 0x1a4;
    pub const PlatformStand: usize = 0x1c5;
    pub const RequiresNeck: usize = 0x1c6;
    pub const RigType: usize = 0x1a8;
    pub const RightLeg: usize = 0x480;
    pub const RightLegR15: usize = 0x530;
    pub const RotationType: usize = 0x1ac;
    pub const SeatPart: usize = 0xe0;
    pub const Sit: usize = 0x1c7;
    pub const Strafe: usize = 0x1c8;
    pub const TargetPoint: usize = 0x130;
    pub const TimerState: usize = 0x1b0;
    pub const UseJumpPower: usize = 0x1c9;
    pub const UsesAvatarCollider: usize = 0x1ca;
    pub const WalkAngleError: usize = 0x1b4;
    pub const WalkDirection: usize = 0x13c;
    pub const WalkSpeed: usize = 0x1b8;
    pub const WalkToPart: usize = 0xf0;
    pub const WalkToPoint: usize = 0x148;
}
pub mod InputAction {
    pub const BoolState: usize = 0x108;
}
pub mod Instance {
    pub const ChildrenHolder: usize = 0x70;
    pub const ClassDescriptor: usize = 0x18;
    pub const FlagsByte: usize = 0x94;
    pub const NameContainer: usize = 0x68;
    pub const Parent: usize = 0x60;
    pub const PredictionMode: usize = 0x97;
}
pub mod InstanceFlagMasks {
    pub const ArchivableMask: usize = 0x8;
    pub const CapabilitiesMask: usize = 0x10;
}
pub mod Lighting {
    pub const Ambient: usize = 0xb8;
    pub const Atmosphere: usize = 0x1CC;
    pub const Brightness: usize = 0x104;
    pub const ClockTime: usize = 0xb0;
    pub const ColorShift_Bottom: usize = 0xc4;
    pub const ColorShift_Top: usize = 0xd0;
    pub const EnvironmentDiffuseScale: usize = 0x108;
    pub const EnvironmentSpecularScale: usize = 0x10c;
    pub const ExposureCompensation: usize = 0x110;
    pub const ExtendLightRangeTo120: usize = 0x114;
    pub const FogColor: usize = 0xdc;
    pub const FogEnd: usize = 0x118;
    pub const FogStart: usize = 0x11c;
    pub const GeographicLatitude: usize = 0x120;
    pub const GlobalShadows: usize = 0x134;
    pub const LightAttenuationMode: usize = 0x124;
    pub const LightingStyle: usize = 0x128;
    pub const OutdoorAmbient: usize = 0xe8;
    pub const Outlines: usize = 0x135;
    pub const PrioritizeLightingQuality: usize = 0x136;
    pub const ShadowColor: usize = 0xf4;
    pub const ShadowSoftness: usize = 0x12c;
    pub const Sky: usize = 0x1BC;
    pub const Technology: usize = 0x130;
}
pub mod LightingParameters {
    pub const GeographicLatitude: usize = 0x120;
    pub const LightColor: usize = 0x14C;
    pub const LightDirection: usize = 0x158;
    pub const MoonPosition: usize = 0x174;
    pub const SkyAmbient: usize = 0x140;
    pub const SkyAmbient2: usize = 0xFFFFFFFFFFFFFFFF;
    pub const Source: usize = 0x164;
    pub const SunPosition: usize = 0x168;
    pub const TrueMoonPosition: usize = 0x174;
    pub const TrueSunPosition: usize = 0x168;
}
pub mod LruHolder {
    pub const MemEnforcedLRUCache: usize = 0x20;
}
pub mod MaterialColors {
    pub const Asphalt: usize = 0x30;
    pub const Basalt: usize = 0x27;
    pub const Brick: usize = 0xf;
    pub const Cobblestone: usize = 0x33;
    pub const Concrete: usize = 0xc;
    pub const CrackedLava: usize = 0x2d;
    pub const Glacier: usize = 0x1b;
    pub const Grass: usize = 0x6;
    pub const Ground: usize = 0x2a;
    pub const Ice: usize = 0x36;
    pub const LeafyGrass: usize = 0x39;
    pub const Limestone: usize = 0x3f;
    pub const Mud: usize = 0x24;
    pub const Pavement: usize = 0x42;
    pub const Rock: usize = 0x18;
    pub const Salt: usize = 0x3c;
    pub const Sand: usize = 0x12;
    pub const Sandstone: usize = 0x21;
    pub const Slate: usize = 0x9;
    pub const Snow: usize = 0x1e;
    pub const WoodPlanks: usize = 0x15;
}
pub mod MemEnforcedLRUCache {
    pub const Head: usize = 0x8;
}
pub mod MeshContentProvider {
    pub const LruHolder: usize = 0xC0;
}
pub mod MeshPart {
    pub const MeshId: usize = 0x2e0;
    pub const MeshSize: usize = 0x1f8;
    pub const TextureId: usize = 0x308;
}
pub mod Model {
    pub const LevelOfDetail: usize = 0x134;
    pub const LodEntity: usize = 0xa8;
    pub const ModelMeshCFrame: usize = 0xf8;
    pub const ModelMeshData: usize = 0xd8;
    pub const ModelMeshSize: usize = 0x128;
    pub const ModelStreamingMode: usize = 0x138;
    pub const PrimaryPart: usize = 0xb8;
    pub const Scale: usize = 0x13c;
    pub const SlimAnimationTarget: usize = 0xc8;
    pub const SlimHash: usize = 0xe0;
    pub const WorldPivotData: usize = 0xf0;
}
pub mod Part {
    pub const Shape: usize = 0x1a9;
}
pub mod ParticleEmitter {
    pub const Acceleration: usize = 0x4d0;
    pub const Brightness: usize = 0x52c;
    pub const Color: usize = 0x420;
    pub const Drag: usize = 0x530;
    pub const EmissionDirection: usize = 0x534;
    pub const Enabled: usize = 0x579;
    pub const FlipbookBlendFrames: usize = 0x57a;
    pub const FlipbookFramerate: usize = 0x4ec;
    pub const FlipbookLayout: usize = 0x538;
    pub const FlipbookMode: usize = 0x53c;
    pub const FlipbookSizeX: usize = 0x540;
    pub const FlipbookSizeY: usize = 0x544;
    pub const FlipbookStartRandom: usize = 0x57b;
    pub const Lifetime: usize = 0x4f4;
    pub const LightEmission: usize = 0x548;
    pub const LightInfluence: usize = 0x54c;
    pub const LocalTransparencyModifier: usize = 0x550;
    pub const LockedToPart: usize = 0x57c;
    pub const Orientation: usize = 0x554;
    pub const Rate: usize = 0x558;
    pub const RotSpeed: usize = 0x4fc;
    pub const Rotation: usize = 0x504;
    pub const Shape: usize = 0x55c;
    pub const ShapeInOut: usize = 0x560;
    pub const ShapePartial: usize = 0x564;
    pub const ShapeStyle: usize = 0x568;
    pub const Size: usize = 0x260;
    pub const Speed: usize = 0x50c;
    pub const SpreadAngle: usize = 0x514;
    pub const Squash: usize = 0x2a0;
    pub const Texture: usize = 0x480;
    pub const TimeScale: usize = 0x56c;
    pub const Transparency: usize = 0x2e0;
    pub const VelocityInheritance: usize = 0x570;
    pub const WindAffectsDrag: usize = 0x57e;
    pub const ZOffset: usize = 0x574;
}
pub mod Player {
    pub const AccountAge: usize = 0x34c;
    pub const AgeChecked: usize = 0x350;
    pub const AppearanceDidLoad: usize = 0x3b4;
    pub const AutoJumpEnabled: usize = 0x3b5;
    pub const CameraFieldOfView: usize = 0x354;
    pub const CameraFrustumRequested: usize = 0x3b6;
    pub const CameraMaxZoomDistance: usize = 0x358;
    pub const CameraMinZoomDistance: usize = 0x35c;
    pub const CameraMode: usize = 0x360;
    pub const CameraViewportSize: usize = 0x344;
    pub const Character: usize = 0x288;
    pub const CharacterAppearance: usize = 0xc0;
    pub const CharacterAppearanceId: usize = 0x2f0;
    pub const ChararacterRegionId: usize = 0x338;
    pub const ChatAvailabilityStatus: usize = 0xd8;
    pub const ChatPrivacyMode: usize = 0x364;
    pub const CloudEditCameraCoordinateFrame: usize = 0x308;
    pub const CloudEditPlayerActive: usize = 0x3b8;
    pub const CountryRegionCodeReplicate: usize = 0xf0;
    pub const DataComplexityLimit: usize = 0x368;
    pub const DataReady: usize = 0x3b9;
    pub const DevCameraOcclusionMode: usize = 0x36c;
    pub const DevComputerCameraMode: usize = 0x370;
    pub const DevEnableMouseLock: usize = 0x3ba;
    pub const DevTouchCameraMode: usize = 0x378;
    pub const DevTouchMovementMode: usize = 0x37c;
    pub const DeviceTrustLevel: usize = 0x380;
    pub const DisplayName: usize = 0x108;
    pub const FollowUserIdReplicated: usize = 0x2f8;
    pub const FrustumStreaming: usize = 0x384;
    pub const GameplayPaused: usize = 0x3bb;
    pub const HasRobloxSubscription: usize = 0x3bc;
    pub const HasVerifiedBadge: usize = 0x3bd;
    pub const HealthDisplayDistance: usize = 0x388;
    pub const InputLatency: usize = 0x38c;
    pub const InternalCharacterAppearanceLoaded: usize = 0x3be;
    pub const InternalSpawnEffectPlayed: usize = 0x3bf;
    pub const MaximumSimulationRadius: usize = 0x390;
    pub const MembershipType: usize = 0x394;
    pub const Mouse: usize = 0x1250;
    pub const NameDisplayDistance: usize = 0x398;
    pub const NeedRegionalFallback: usize = 0x3c0;
    pub const Neutral: usize = 0x3c1;
    pub const OsPlatform: usize = 0x120;
    pub const PartyId: usize = 0x138;
    pub const PendingRequestedTool: usize = 0x298;
    pub const PlatformName: usize = 0x150;
    pub const RawJoinData: usize = 0x168;
    pub const ReplicationFocus: usize = 0x2a8;
    pub const SimulationRadius: usize = 0x3a0;
    pub const Team: usize = 0xFFFFFFFFFFFFFFFF;
    pub const TeamColor: usize = 0x3a4;
    pub const TeleportedIn: usize = 0x3c3;
    pub const ThirdPartyTextChatRestrictionStatus: usize = 0x3a8;
    pub const UnfilteredChat: usize = 0x3c4;
    pub const User: usize = 0xa0;
    pub const UserId: usize = 0xb8;
    pub const UserIdModeReplicate: usize = 0x3ac;
    pub const VRDevice: usize = 0x180;
    pub const VREnabled: usize = 0x3c5;
    pub const VoiceChatVolume: usize = 0x3b0;
}
pub mod PlayerMouse {
    pub const Icon: usize = 0xa0;
    pub const Workspace: usize = 0x130;
}
pub mod Players {
    pub const BanningEnabled: usize = 0x12c;
    pub const CharacterAutoLoads: usize = 0x12d;
    pub const LocalPlayer: usize = 0x108;
    pub const MaxPlayers: usize = 0x120;
    pub const PreferredPlayers: usize = 0x124;
    pub const RespawnTime: usize = 0x128;
    pub const ServerGitHash: usize = 0xa8;
    pub const ServerLogPrefix: usize = 0xc0;
    pub const UseStrafingAnimations: usize = 0x12e;
}
pub mod Primitive {
    pub const AssemblyAngularVelocity: usize = 0xEC;
    pub const AssemblyLinearVelocity: usize = 0xE0;
    pub const CFrame: usize = 0xB0;
    pub const Flags: usize = 0x1BE;
    pub const FlagsByte: usize = 0x1BE;
    pub const Orientation: usize = 0xB0;
    pub const Position: usize = 0xD4;
    pub const PrimitiveFlags: usize = 0x1BE;
    pub const Rotation: usize = 0xB0;
    pub const Size: usize = 0x1C4;
}
pub mod PrimitiveFlags {
    pub const CanCollide: usize = 0x8;
    pub const CanCollideMask: usize = 0x8;
}
pub mod PropertyDescriptor {
    pub const GetSetImpl: usize = 0xB8;
    pub const TType: usize = 0x70;
}
pub mod ProximityPrompt {
    pub const ActionText: usize = 0x98;
    pub const AutoLocalize: usize = 0x124;
    pub const ClickablePrompt: usize = 0x125;
    pub const Enabled: usize = 0x126;
    pub const Exclusivity: usize = 0x108;
    pub const GamepadKeyCode: usize = 0x10c;
    pub const HoldDuration: usize = 0x110;
    pub const KeyboardKeyCode: usize = 0x114;
    pub const MaxActivationDistance: usize = 0x118;
    pub const MaxIndicatorDistance: usize = 0x11c;
    pub const ObjectText: usize = 0xc8;
    pub const RequiresLineOfSight: usize = 0x127;
    pub const RootLocalizationTable: usize = 0xe0;
    pub const Style: usize = 0x120;
    pub const UIOffset: usize = 0x100;
}
pub mod RenderView {
    pub const LightingValid: usize = 0x279;
    pub const SkyboxValid: usize = 0x278;
}
pub mod Seat {
    pub const Occupant: usize = 0x1e8;
}
pub mod Sky {
    pub const CelestialBodiesShown: usize = 0x1f8;
    pub const MoonAngularSize: usize = 0x1ec;
    pub const MoonTextureId: usize = 0xa0;
    pub const SkyboxBk: usize = 0xc8;
    pub const SkyboxDn: usize = 0xf0;
    pub const SkyboxFt: usize = 0x118;
    pub const SkyboxLf: usize = 0x140;
    pub const SkyboxOrientation: usize = 0x1e0;
    pub const SkyboxRt: usize = 0x168;
    pub const SkyboxUp: usize = 0x190;
    pub const StarCount: usize = 0x1f0;
    pub const SunAngularSize: usize = 0x1f4;
    pub const SunTextureId: usize = 0x1b8;
}
pub mod Sound {
    pub const AcousticSimulationEnabled: usize = 0x10c;
    pub const AssetRepresentation: usize = 0xf0;
    pub const LoopRegion: usize = 0xe0;
    pub const Looped: usize = 0x10d;
    pub const PlayOnRemove: usize = 0x10e;
    pub const PlaybackRegion: usize = 0xe8;
    pub const PlaybackRegionsEnabled: usize = 0x10f;
    pub const PlaybackSpeed: usize = 0xf4;
    pub const Playing: usize = 0x110;
    pub const RollOffMaxDistance: usize = 0xf8;
    pub const RollOffMinDistance: usize = 0xfc;
    pub const RollOffMode: usize = 0x100;
    pub const SoundGroup: usize = 0xc8;
    pub const SoundId: usize = 0xa0;
    pub const UsageContextPermission: usize = 0x104;
    pub const Volume: usize = 0x108;
}
pub mod SpawnLocation {
    pub const AllowTeamChangeOnTouch: usize = 0x1c0;
    pub const Duration: usize = 0x1b8;
    pub const Enabled: usize = 0x1c1;
    pub const Neutral: usize = 0x1c2;
    pub const TeamColor: usize = 0x1bc;
}
pub mod SpecialMesh {
    pub const MeshId: usize = 0xd0;
    pub const Offset: usize = 0xa0;
    pub const Scale: usize = 0xac;
    pub const TextureId: usize = 0xf8;
    pub const VertexColor: usize = 0xb8;
}
pub mod StatsItem {
    pub const Value: usize = 0x98;
}
pub mod SunRaysEffect {
    pub const Enabled: usize = 0x98;
    pub const Intensity: usize = 0x9c;
    pub const Spread: usize = 0xa0;
}
pub mod SurfaceAppearance {
    pub const AlphaMode: usize = 0x1a8;
    pub const Color: usize = 0x190;
    pub const ColorMap: usize = 0xa0;
    pub const EmissiveMaskContent: usize = 0xc8;
    pub const EmissiveStrength: usize = 0x1ac;
    pub const EmissiveTint: usize = 0x19c;
    pub const MetalnessMap: usize = 0xf0;
    pub const NormalMap: usize = 0x118;
    pub const ResampleMode: usize = 0x1b0;
    pub const RoughnessMap: usize = 0x140;
    pub const SurfaceSlot: usize = 0x1b4;
}
pub mod TaskScheduler {
    pub const JobName: usize = 0x18;
    pub const MaxFps: usize = 0xB8;
    pub const Pointer: usize = 0x7ABF738;
}
pub mod Team {
    pub const AutoAssignable: usize = 0xa4;
    pub const AutoColorCharacters: usize = 0xa5;
    pub const Score: usize = 0x9c;
    pub const TeamColor: usize = 0xa0;
}
pub mod Terrain {
    pub const AcquisitionMethod: usize = 0x1c4;
    pub const Decoration: usize = 0x1e0;
    pub const ExpandedTerrainResolved: usize = 0x1e1;
    pub const GrassLength: usize = 0x1c8;
    pub const LastUsedModificationMethod: usize = 0x1cc;
    pub const MaterialColors: usize = 0x498;
    pub const SmoothVoxelsUpgraded: usize = 0x1e2;
    pub const WaterColor: usize = 0x1b8;
    pub const WaterReflectance: usize = 0x1d0;
    pub const WaterTransparency: usize = 0x1d4;
    pub const WaterWaveSize: usize = 0x1d8;
    pub const WaterWaveSpeed: usize = 0x1dc;
}
pub mod TextButton {
    pub const LineHeight: usize = 0xd38;
}
pub mod TextLabel {
    pub const LineHeight: usize = 0xab0;
}
pub mod Textures {
    pub const Texture: usize = 0x190;
    pub const Texture_Texture: usize = 0xFFFFFFFFFFFFFFFF;
}
pub mod Tool {
    pub const CanBeDropped: usize = 0x440;
    pub const Enabled: usize = 0x441;
    pub const Grip: usize = 0x410;
    pub const ManualActivationOnly: usize = 0x442;
    pub const RequiresHandle: usize = 0x443;
    pub const TextureId: usize = 0x308;
    pub const ToolTip: usize = 0x3f8;
}
pub mod UnionOperation {
    pub const AssetId: usize = 0x2e0;
}
pub mod Value {
    pub const Value: usize = 0xA0;
}
pub mod VehicleSeat {
    pub const Disabled: usize = 0x214;
    pub const HeadsUpDisplay: usize = 0x215;
    pub const MaxSpeed: usize = 0x200;
    pub const Occupant: usize = 0x1e0;
    pub const SteerFloat: usize = 0x204;
    pub const ThrottleFloat: usize = 0x208;
    pub const Torque: usize = 0x20c;
    pub const TurnSpeed: usize = 0x210;
}
pub mod VisualEngine {
    pub const FakeDataModel: usize = 0xD90;
    pub const Pointer: usize = 0x7A77A38;
    pub const RenderView: usize = 0xC40;
    pub const ViewMatrix: usize = 0x1A0;
}
pub mod Weld {
    pub const Part0: usize = 0x100;
    pub const Part1: usize = 0x110;
}
pub mod WeldConstraint {
    pub const Enabled: usize = 0xc0;
    pub const Part0: usize = 0xa0;
    pub const Part1: usize = 0xb0;
}
pub mod Workspace {
    pub const CurrentCamera: usize = 0x468;
    pub const DistributedGameTime: usize = 0x488;
    pub const ReadOnlyGravity: usize = 0x988;
    pub const ReplicateInstanceDestroySetting: usize = 0xFFFFFFFFFFFFFFFF;
    pub const World: usize = 0x3d0;
}
pub mod World {
    pub const FallenPartsDestroyHeight: usize = 0x284;
    pub const FallenPartsDestroyHeightFallback: usize = 0x288;
    pub const Gravity: usize = 0x290;
    pub const GravityFallback: usize = 0x294;
    pub const Primitives: usize = 0x2F8;
    pub const WorldSteps: usize = 0x880;
}
pub mod accessory {
    pub const accessorytype: usize = 0x158;
    pub const archivable: usize = 0x94;
    pub const attachmentforward: usize = 0xa8;
    pub const attachmentpoint: usize = 0xa0;
    pub const attachmentpos: usize = 0xc4;
    pub const attachmentright: usize = 0xa0;
    pub const attachmentup: usize = 0xa4;
    pub const backendaccoutrementstate: usize = 0xd0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod accessorydescription {
    pub const accessorytype: usize = 0xd4;
    pub const archivable: usize = 0x94;
    pub const assetid: usize = 0xa8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const instance: usize = 0x98;
    pub const islayered: usize = 0xe0;
    pub const name: usize = 0x68;
    pub const order: usize = 0xd8;
    pub const parent: usize = 0x60;
    pub const position: usize = 0xb0;
    pub const predictionmode: usize = 0x97;
    pub const puffiness: usize = 0xdc;
    pub const rotation: usize = 0xbc;
    pub const sandboxed: usize = 0x94;
    pub const scale: usize = 0xc8;
}
pub mod accountservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod accoutrement {
    pub const archivable: usize = 0x94;
    pub const attachmentforward: usize = 0xa8;
    pub const attachmentpoint: usize = 0xa0;
    pub const attachmentpos: usize = 0xc4;
    pub const attachmentright: usize = 0xa0;
    pub const attachmentup: usize = 0xa4;
    pub const backendaccoutrementstate: usize = 0xd0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod achievementservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod actor {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const levelofdetail: usize = 0x134;
    pub const lodentity: usize = 0xa8;
    pub const modelmeshcframe: usize = 0xf8;
    pub const modelmeshdata: usize = 0xd8;
    pub const modelmeshsize: usize = 0x128;
    pub const modelstreamingmode: usize = 0x138;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const primarypart: usize = 0xb8;
    pub const sandboxed: usize = 0x94;
    pub const scale: usize = 0x13c;
    pub const scalefactor: usize = 0x13c;
    pub const slimanimationtarget: usize = 0xc8;
    pub const slimhash: usize = 0xe0;
    pub const slimnormalizationdata: usize = 0xe8;
    pub const worldpivotdata: usize = 0xf0;
}
pub mod adgui {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const active: usize = 0x49c;
    pub const adornee: usize = 0x488;
    pub const adshape: usize = 0x5b8;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x260;
    pub const enablevideoads: usize = 0x5bc;
    pub const face: usize = 0x498;
    pub const fallbackimage: usize = 0x588;
    pub const fallbackimagecontent: usize = 0x588;
    pub const inputsinkenabled: usize = 0x258;
    pub const isnotoccluded: usize = 0x11d;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const resetonspawn: usize = 0x261;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const sandboxed: usize = 0x94;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const tabkeyboardnavigation: usize = 0x262;
    pub const totalgroupscale: usize = 0x118;
    pub const zindexbehavior: usize = 0x25c;
}
pub mod adplacement {
    pub const activationinstance: usize = 0xf0;
    pub const adformat: usize = 0x108;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const placementid: usize = 0x100;
    pub const predictionmode: usize = 0x97;
    pub const rewardid: usize = 0xc0;
    pub const rewardname: usize = 0xd8;
    pub const sandboxed: usize = 0x94;
    pub const visible: usize = 0x10c;
}
pub mod adportal {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const portalinvalidreason: usize = 0x98;
    pub const portalversion: usize = 0xb0;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod adservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod advanceddragger {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod aircontroller {
    pub const active: usize = 0xa4;
    pub const archivable: usize = 0x94;
    pub const balancemaxtorque: usize = 0xcc;
    pub const balancerigidityenabled: usize = 0xa5;
    pub const balancespeed: usize = 0xd0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const linearimpulse: usize = 0xc0;
    pub const maintainangularmomentum: usize = 0xe0;
    pub const maintainlinearmomentum: usize = 0xe1;
    pub const movemaxforce: usize = 0xd4;
    pub const movespeedfactor: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const turnmaxtorque: usize = 0xd8;
    pub const turnspeedfactor: usize = 0xdc;
}
pub mod alignorientation {
    pub const aligntype: usize = 0x188;
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0xf8;
    pub const attachment1: usize = 0x118;
    pub const cframe: usize = 0x158;
    pub const color: usize = 0xd8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa1;
    pub const lookatposition: usize = 0x158;
    pub const maxangularvelocity: usize = 0x18c;
    pub const maxtorque: usize = 0x190;
    pub const mode: usize = 0x194;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const primaryaxis: usize = 0x158;
    pub const primaryaxisonly: usize = 0x19c;
    pub const reactiontorqueenabled: usize = 0x19d;
    pub const responsiveness: usize = 0x198;
    pub const rigidityenabled: usize = 0x19e;
    pub const sandboxed: usize = 0x94;
    pub const secondaryaxis: usize = 0x158;
    pub const visible: usize = 0xdc;
}
pub mod alignposition {
    pub const applyatcenterofmass: usize = 0x188;
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0xf8;
    pub const attachment1: usize = 0x118;
    pub const color: usize = 0xd8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa1;
    pub const forcelimitmode: usize = 0x170;
    pub const forcerelativeto: usize = 0x174;
    pub const maxaxesforce: usize = 0x158;
    pub const maxforce: usize = 0x178;
    pub const maxvelocity: usize = 0x17c;
    pub const mode: usize = 0x180;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const position: usize = 0x164;
    pub const predictionmode: usize = 0x97;
    pub const reactionforceenabled: usize = 0x189;
    pub const responsiveness: usize = 0x184;
    pub const rigidityenabled: usize = 0x18a;
    pub const sandboxed: usize = 0x94;
    pub const visible: usize = 0xdc;
}
pub mod analyticsservice {
    pub const apikey: usize = 0xb0;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod angularvelocity {
    pub const angularvelocity: usize = 0x158;
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0xf8;
    pub const attachment1: usize = 0x118;
    pub const color: usize = 0xd8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa1;
    pub const maxtorque: usize = 0x164;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const reactiontorqueenabled: usize = 0x16c;
    pub const relativeto: usize = 0x168;
    pub const sandboxed: usize = 0x94;
    pub const visible: usize = 0xdc;
}
pub mod animatedimageservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod animation {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod animationclip {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const guid: usize = 0xa4;
    pub const guidbinarystring: usize = 0xa4;
    pub const r#loop: usize = 0xb4;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const priority: usize = 0xa0;
    pub const sandboxed: usize = 0x94;
}
pub mod animationclipprovider {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod animationconstraint {
    pub const angulardamping: usize = 0x158;
    pub const angularstrength: usize = 0x15c;
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0xf8;
    pub const attachment1: usize = 0x118;
    pub const color: usize = 0xd8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa1;
    pub const enableskinning: usize = 0x170;
    pub const iskinematic: usize = 0x171;
    pub const lineardamping: usize = 0x160;
    pub const linearstrength: usize = 0x164;
    pub const maxforce: usize = 0x168;
    pub const maxtorque: usize = 0x16c;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const visible: usize = 0xdc;
}
pub mod animationcontroller {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod animationfromvideocreatorservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod animationgraphdefinition {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const guid: usize = 0xa4;
    pub const guidbinarystring: usize = 0xa4;
    pub const r#loop: usize = 0xb4;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const priority: usize = 0xa0;
    pub const sandboxed: usize = 0x94;
}
pub mod animationnode {
}
pub mod animationnodedefinition {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const nodeid: usize = 0x98;
    pub const nodetype: usize = 0xb8;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod animationplayer {
    pub const archivable: usize = 0x94;
    pub const autoplay: usize = 0x110;
    pub const currentframe: usize = 0x108;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x111;
    pub const isactive: usize = 0x112;
    pub const isplaying: usize = 0x113;
    pub const r#loop: usize = 0x114;
    pub const name: usize = 0x68;
    pub const parametersserialize: usize = 0xc0;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const speed: usize = 0x10c;
    pub const timeposition: usize = 0x100;
    pub const track: usize = 0xd8;
}
pub mod animationrigdata {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod animationstreamtrack {
    pub const animation: usize = 0xd8;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const weighttarget: usize = 0xa8;
}
pub mod animationtrack {
    pub const animation: usize = 0xa0;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const looped: usize = 0xcd;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const priority: usize = 0xb8;
    pub const sandboxed: usize = 0x94;
    pub const speed: usize = 0xbc;
    pub const timeposition: usize = 0xc0;
    pub const weighttarget: usize = 0xc8;
}
pub mod animationvaluenodedefinition {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const nodeid: usize = 0x98;
    pub const nodetype: usize = 0xb0;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod animationvalueoutputdefinition {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod animator {
    pub const animationid0: usize = 0x2d8;
    pub const animationid1: usize = 0x2e0;
    pub const animationid10: usize = 0x2e8;
    pub const animationid11: usize = 0x2f0;
    pub const animationid12: usize = 0x2f8;
    pub const animationid13: usize = 0x300;
    pub const animationid14: usize = 0x308;
    pub const animationid15: usize = 0x310;
    pub const animationid2: usize = 0x318;
    pub const animationid3: usize = 0x320;
    pub const animationid4: usize = 0x328;
    pub const animationid5: usize = 0x330;
    pub const animationid6: usize = 0x338;
    pub const animationid7: usize = 0x340;
    pub const animationid8: usize = 0x348;
    pub const animationid9: usize = 0x350;
    pub const animtrackmetadata0: usize = 0x38c;
    pub const animtrackmetadata1: usize = 0x390;
    pub const animtrackmetadata10: usize = 0x394;
    pub const animtrackmetadata11: usize = 0x398;
    pub const animtrackmetadata12: usize = 0x39c;
    pub const animtrackmetadata13: usize = 0x3a0;
    pub const animtrackmetadata14: usize = 0x3a4;
    pub const animtrackmetadata15: usize = 0x3a8;
    pub const animtrackmetadata2: usize = 0x3ac;
    pub const animtrackmetadata3: usize = 0x3b0;
    pub const animtrackmetadata4: usize = 0x3b4;
    pub const animtrackmetadata5: usize = 0x3b8;
    pub const animtrackmetadata6: usize = 0x3bc;
    pub const animtrackmetadata7: usize = 0x3c0;
    pub const animtrackmetadata8: usize = 0x3c4;
    pub const animtrackmetadata9: usize = 0x3c8;
    pub const animtrackplaystate0: usize = 0xd8;
    pub const animtrackplaystate1: usize = 0xe8;
    pub const animtrackplaystate10: usize = 0xf8;
    pub const animtrackplaystate11: usize = 0x108;
    pub const animtrackplaystate12: usize = 0x118;
    pub const animtrackplaystate13: usize = 0x128;
    pub const animtrackplaystate14: usize = 0x138;
    pub const animtrackplaystate15: usize = 0x148;
    pub const animtrackplaystate2: usize = 0x158;
    pub const animtrackplaystate3: usize = 0x168;
    pub const animtrackplaystate4: usize = 0x178;
    pub const animtrackplaystate5: usize = 0x188;
    pub const animtrackplaystate6: usize = 0x198;
    pub const animtrackplaystate7: usize = 0x1a8;
    pub const animtrackplaystate8: usize = 0x1b8;
    pub const animtrackplaystate9: usize = 0x1c8;
    pub const animtrackweight0: usize = 0x1d8;
    pub const animtrackweight1: usize = 0x1e8;
    pub const animtrackweight10: usize = 0x1f8;
    pub const animtrackweight11: usize = 0x208;
    pub const animtrackweight12: usize = 0x218;
    pub const animtrackweight13: usize = 0x228;
    pub const animtrackweight14: usize = 0x238;
    pub const animtrackweight15: usize = 0x248;
    pub const animtrackweight2: usize = 0x258;
    pub const animtrackweight3: usize = 0x268;
    pub const animtrackweight4: usize = 0x278;
    pub const animtrackweight5: usize = 0x288;
    pub const animtrackweight6: usize = 0x298;
    pub const animtrackweight7: usize = 0x2a8;
    pub const animtrackweight8: usize = 0x2b8;
    pub const animtrackweight9: usize = 0x2c8;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const facsreplicationdata: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const preferlodenabled: usize = 0x3cc;
    pub const rootmotion: usize = 0x358;
    pub const rootmotionweight: usize = 0x388;
    pub const sandboxed: usize = 0x94;
}
pub mod appagesignalsservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod apphandle {
}
pub mod applifecycleobserverservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod appratingpromptservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod appstorageservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod appupdateservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod archandles {
    pub const adornee: usize = 0xd8;
    pub const archivable: usize = 0x94;
    pub const axes: usize = 0x104;
    pub const color: usize = 0xc0;
    pub const color3: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const mousebutton1downconnectioncount: usize = 0x108;
    pub const mousebutton1upconnectioncount: usize = 0x10c;
    pub const mousedragconnectioncount: usize = 0x110;
    pub const mouseenterconnectioncount: usize = 0x114;
    pub const mouseleaveconnectioncount: usize = 0x118;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const transparency: usize = 0xcc;
    pub const visible: usize = 0xd0;
}
pub mod assetcounterservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod assetdeliveryproxy {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const interface: usize = 0xb0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const port: usize = 0x108;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const startserver: usize = 0xcc;
}
pub mod assetpatchsettings {
    pub const archivable: usize = 0x94;
    pub const contentid: usize = 0x98;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const outputpath: usize = 0xb0;
    pub const parent: usize = 0x60;
    pub const patchid: usize = 0xc8;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod assetqualityservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod assetservice {
    pub const allowinsertfreeassets: usize = 0xa1;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod assetsoundeffect {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa4;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const priority: usize = 0xa0;
    pub const sandboxed: usize = 0x94;
}
pub mod atmosphere {
    pub const archivable: usize = 0x94;
    pub const color: usize = 0xa0;
    pub const datacost: usize = 0xb0;
    pub const decay: usize = 0xac;
    pub const definescapabilities: usize = 0x94;
    pub const density: usize = 0xb8;
    pub const glare: usize = 0xbc;
    pub const haze: usize = 0xc0;
    pub const name: usize = 0x68;
    pub const offset: usize = 0xc4;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const startdistance: usize = 0xc8;
}
pub mod atmospheresensor {
    pub const airdensity: usize = 0x254;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const relativewindvelocity: usize = 0x248;
    pub const sandboxed: usize = 0x94;
    pub const updatetype: usize = 0x98;
}
pub mod attachment {
    pub const archivable: usize = 0x94;
    pub const axis: usize = 0xa0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const position: usize = 0xac;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const secondaryaxis: usize = 0xb8;
    pub const visible: usize = 0xc4;
}
pub mod audioanalyzer {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const spectrumenabled: usize = 0x124;
    pub const windowsize: usize = 0x120;
}
pub mod audiochannelmixer {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const layout: usize = 0x120;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod audiochannelsplitter {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const layout: usize = 0x120;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod audiochorus {
    pub const archivable: usize = 0x94;
    pub const bypass: usize = 0x12c;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const depth: usize = 0x120;
    pub const mix: usize = 0x124;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const rate: usize = 0x128;
    pub const sandboxed: usize = 0x94;
}
pub mod audiocompressor {
    pub const archivable: usize = 0x94;
    pub const attack: usize = 0x120;
    pub const bypass: usize = 0x134;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const makeupgain: usize = 0x124;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const ratio: usize = 0x128;
    pub const release: usize = 0x12c;
    pub const sandboxed: usize = 0x94;
    pub const threshold: usize = 0x130;
}
pub mod audiodeviceinput {
    pub const accesstype: usize = 0x158;
    pub const active: usize = 0x160;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const dictationenabled: usize = 0x161;
    pub const echocancellation: usize = 0x162;
    pub const gaincontrol: usize = 0x163;
    pub const muted: usize = 0x164;
    pub const mutedbylocaluser: usize = 0x165;
    pub const name: usize = 0x68;
    pub const noisesuppression: usize = 0x166;
    pub const parent: usize = 0x60;
    pub const player: usize = 0x148;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const streaming: usize = 0x167;
    pub const volume: usize = 0x15c;
}
pub mod audiodeviceoutput {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const player: usize = 0x120;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod audiodistortion {
    pub const archivable: usize = 0x94;
    pub const bypass: usize = 0x124;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const level: usize = 0x120;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod audioecho {
    pub const archivable: usize = 0x94;
    pub const bypass: usize = 0x134;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const delaytime: usize = 0x120;
    pub const drylevel: usize = 0x124;
    pub const feedback: usize = 0x128;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const ramptime: usize = 0x12c;
    pub const sandboxed: usize = 0x94;
    pub const wetlevel: usize = 0x130;
}
pub mod audioemitter {
    pub const acousticsimulationenabled: usize = 0x168;
    pub const archivable: usize = 0x94;
    pub const audiointeractiongroup: usize = 0x138;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const diffractionenabled: usize = 0x150;
    pub const distanceattenuationbounds: usize = 0x148;
    pub const distanceattenuationmode: usize = 0x154;
    pub const name: usize = 0x68;
    pub const occlusionenabled: usize = 0x158;
    pub const parent: usize = 0x60;
    pub const positioninstance: usize = 0x120;
    pub const positiontype: usize = 0x15c;
    pub const predictionmode: usize = 0x97;
    pub const reverbenabled: usize = 0x160;
    pub const sandboxed: usize = 0x94;
    pub const simulationfidelity: usize = 0x164;
}
pub mod audioequalizer {
    pub const archivable: usize = 0x94;
    pub const bypass: usize = 0x134;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const highgain: usize = 0x128;
    pub const lowgain: usize = 0x12c;
    pub const midgain: usize = 0x130;
    pub const midrange: usize = 0x120;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod audiofader {
    pub const archivable: usize = 0x94;
    pub const bypass: usize = 0x124;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const volume: usize = 0x120;
}
pub mod audiofilter {
    pub const archivable: usize = 0x94;
    pub const bypass: usize = 0x130;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const filtertype: usize = 0x120;
    pub const frequency: usize = 0x124;
    pub const gain: usize = 0x128;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const q: usize = 0x12c;
    pub const sandboxed: usize = 0x94;
}
pub mod audioflanger {
    pub const archivable: usize = 0x94;
    pub const bypass: usize = 0x12c;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const depth: usize = 0x120;
    pub const mix: usize = 0x124;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const rate: usize = 0x128;
    pub const sandboxed: usize = 0x94;
}
pub mod audiofocusservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod audiogate {
    pub const archivable: usize = 0x94;
    pub const attack: usize = 0x128;
    pub const bypass: usize = 0x130;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const release: usize = 0x12c;
    pub const sandboxed: usize = 0x94;
    pub const threshold: usize = 0x120;
}
pub mod audiolimiter {
    pub const archivable: usize = 0x94;
    pub const bypass: usize = 0x128;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const maxlevel: usize = 0x120;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const release: usize = 0x124;
    pub const sandboxed: usize = 0x94;
}
pub mod audiolistener {
    pub const acousticsimulationenabled: usize = 0x15c;
    pub const archivable: usize = 0x94;
    pub const audiointeractiongroup: usize = 0x138;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const diffractionenabled: usize = 0x148;
    pub const name: usize = 0x68;
    pub const occlusionenabled: usize = 0x14c;
    pub const parent: usize = 0x60;
    pub const positioninstance: usize = 0x120;
    pub const positiontype: usize = 0x150;
    pub const predictionmode: usize = 0x97;
    pub const reverbenabled: usize = 0x154;
    pub const sandboxed: usize = 0x94;
    pub const simulationfidelity: usize = 0x158;
}
pub mod audiopages {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isfinished: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod audiopitchshifter {
    pub const archivable: usize = 0x94;
    pub const bypass: usize = 0x128;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const pitch: usize = 0x120;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const windowsize: usize = 0x124;
}
pub mod audioplayer {
    pub const archivable: usize = 0x94;
    pub const asset: usize = 0x128;
    pub const assetrepresentation: usize = 0x150;
    pub const audiocontent: usize = 0x128;
    pub const autoload: usize = 0x158;
    pub const autoplay: usize = 0x159;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isplaying: usize = 0x15a;
    pub const looping: usize = 0x15b;
    pub const loopregion: usize = 0x140;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const playbackregion: usize = 0x148;
    pub const playbackspeed: usize = 0x130;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const timeposition: usize = 0x138;
    pub const volume: usize = 0x154;
}
pub mod audiorecorder {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isrecording: usize = 0x124;
    pub const layout: usize = 0x120;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod audioreverb {
    pub const archivable: usize = 0x94;
    pub const bypass: usize = 0x150;
    pub const datacost: usize = 0xb0;
    pub const decayratio: usize = 0x120;
    pub const decaytime: usize = 0x124;
    pub const definescapabilities: usize = 0x94;
    pub const density: usize = 0x128;
    pub const diffusion: usize = 0x12c;
    pub const drylevel: usize = 0x130;
    pub const earlydelaytime: usize = 0x134;
    pub const highcutfrequency: usize = 0x138;
    pub const latedelaytime: usize = 0x13c;
    pub const lowshelffrequency: usize = 0x140;
    pub const lowshelfgain: usize = 0x144;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const referencefrequency: usize = 0x148;
    pub const sandboxed: usize = 0x94;
    pub const wetlevel: usize = 0x14c;
}
pub mod audiosearchparams {
    pub const album: usize = 0xa0;
    pub const archivable: usize = 0x94;
    pub const artist: usize = 0xb8;
    pub const audiosubtype: usize = 0x118;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const maxduration: usize = 0x11c;
    pub const maxpagesize: usize = 0x120;
    pub const minduration: usize = 0x124;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const searchkeyword: usize = 0xd0;
    pub const sorttype: usize = 0x128;
    pub const tag: usize = 0xe8;
    pub const title: usize = 0x100;
}
pub mod audiospeechtotext {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const dictationenabled: usize = 0x170;
    pub const disablevoicedetection: usize = 0x171;
    pub const enabled: usize = 0x173;
    pub const enablevolumecheck: usize = 0x172;
    pub const locale: usize = 0x120;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const streaming: usize = 0x174;
    pub const text: usize = 0x138;
    pub const usagetype: usize = 0x150;
    pub const voicedetected: usize = 0x175;
    pub const voicedetectedoverride: usize = 0x176;
}
pub mod audiostreamreader {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const layout: usize = 0x118;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sampleformat: usize = 0x11c;
    pub const samplerate: usize = 0x120;
    pub const sandboxed: usize = 0x94;
    pub const windowsize: usize = 0x124;
}
pub mod audiostreamwriter {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const layout: usize = 0x118;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sampleformat: usize = 0x11c;
    pub const samplerate: usize = 0x120;
    pub const sandboxed: usize = 0x94;
    pub const windowsize: usize = 0x124;
}
pub mod audiotexttospeech {
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x168;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isplaying: usize = 0x169;
    pub const looping: usize = 0x16a;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const pitch: usize = 0x158;
    pub const playbackspeed: usize = 0x15c;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const speed: usize = 0x160;
    pub const text: usize = 0x120;
    pub const timeposition: usize = 0x150;
    pub const voiceid: usize = 0x138;
    pub const volume: usize = 0x164;
}
pub mod audiotremolo {
    pub const archivable: usize = 0x94;
    pub const bypass: usize = 0x138;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const depth: usize = 0x120;
    pub const duty: usize = 0x124;
    pub const frequency: usize = 0x128;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const shape: usize = 0x12c;
    pub const skew: usize = 0x130;
    pub const square: usize = 0x134;
}
pub mod audiowindsynthesizer {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x134;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const positioninstance: usize = 0x118;
    pub const positiontype: usize = 0x128;
    pub const predictionmode: usize = 0x97;
    pub const profile: usize = 0x12c;
    pub const sandboxed: usize = 0x94;
    pub const volume: usize = 0x130;
}
pub mod aurorascript {
    pub const archivable: usize = 0x94;
    pub const cachedremotesource: usize = 0xa0;
    pub const cachedremotesourceloadstate: usize = 0xd0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enableculling: usize = 0x120;
    pub const enablelod: usize = 0x121;
    pub const hasassociateddrafts: usize = 0xd4;
    pub const isdifferentfromfilesystem: usize = 0xd5;
    pub const isplayerscript: usize = 0xd6;
    pub const lodcriticality: usize = 0x118;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const priority: usize = 0x11c;
    pub const sandboxed: usize = 0x94;
    pub const sandboxedsource: usize = 0xd8;
    pub const scriptguid: usize = 0xb8;
}
pub mod aurorascriptobject {
    pub const archivable: usize = 0x94;
    pub const behaviorweak: usize = 0x98;
    pub const boundinstanceweak: usize = 0xa8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const frameid: usize = 0xb8;
    pub const lodlevel: usize = 0xbc;
    pub const maxfrequency: usize = 0xc0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const priorframeinvoked: usize = 0xc4;
    pub const sandboxed: usize = 0x94;
}
pub mod aurorascriptservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod auroraservice {
    pub const archivable: usize = 0x94;
    pub const bufferfullinputcount: usize = 0xc8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const hashroundingpoint: usize = 0xb8;
    pub const ignorerotation: usize = 0xdc;
    pub const inputdroprate: usize = 0xcc;
    pub const lockstepidoffset: usize = 0xdd;
    pub const name: usize = 0x68;
    pub const outoforderinputcount: usize = 0xd0;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const rccheartbeatfps: usize = 0xc0;
    pub const rollbackoffset: usize = 0xd4;
    pub const sandboxed: usize = 0x94;
    pub const toooldinputcount: usize = 0xd8;
}
pub mod avatarabilityrules {
    pub const archivable: usize = 0x94;
    pub const charactercontrollermode: usize = 0x98;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enableclimbing: usize = 0x9c;
    pub const enablecrouching: usize = 0x9d;
    pub const enablefallingdown: usize = 0x9e;
    pub const enablegettingup: usize = 0x9f;
    pub const enableholding: usize = 0xa0;
    pub const enablejumping: usize = 0xa1;
    pub const enablereaching: usize = 0xa2;
    pub const enablerunning: usize = 0xa3;
    pub const enablesitting: usize = 0xa4;
    pub const enablesprinting: usize = 0xa5;
    pub const enableswimming: usize = 0xa6;
    pub const enableturning: usize = 0xa7;
    pub const highfidelitymotionenabled: usize = 0xa8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod avataraccessoryrules {
    pub const accessorymode: usize = 0x124;
    pub const archivable: usize = 0x94;
    pub const backaccessoryoverride: usize = 0x98;
    pub const backaccessoryoverridestorage: usize = 0x98;
    pub const customaccessorymode: usize = 0x128;
    pub const custombackaccessoryenabled: usize = 0x130;
    pub const custombackaccessoryid: usize = 0xa0;
    pub const customfaceaccessoryenabled: usize = 0x131;
    pub const customfaceaccessoryid: usize = 0xa8;
    pub const customfrontaccessoryenabled: usize = 0x132;
    pub const customfrontaccessoryid: usize = 0xb0;
    pub const customhairaccessoryenabled: usize = 0x133;
    pub const customhairaccessoryid: usize = 0xb8;
    pub const customheadaccessoryenabled: usize = 0x134;
    pub const customheadaccessoryid: usize = 0xc0;
    pub const customneckaccessoryenabled: usize = 0x135;
    pub const customneckaccessoryid: usize = 0xc8;
    pub const customshoulderaccessoryenabled: usize = 0x136;
    pub const customshoulderaccessoryid: usize = 0xd0;
    pub const customwaistaccessoryenabled: usize = 0x137;
    pub const customwaistaccessoryid: usize = 0xd8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enableemissives: usize = 0x138;
    pub const enablesound: usize = 0x139;
    pub const enablespawneffects: usize = 0x13a;
    pub const enablevfx: usize = 0x13b;
    pub const faceaccessoryoverride: usize = 0xe0;
    pub const faceaccessoryoverridestorage: usize = 0xe0;
    pub const frontaccessoryoverride: usize = 0xe8;
    pub const frontaccessoryoverridestorage: usize = 0xe8;
    pub const hairaccessoryoverride: usize = 0xf0;
    pub const hairaccessoryoverridestorage: usize = 0xf0;
    pub const headaccessoryoverride: usize = 0xf8;
    pub const headaccessoryoverridestorage: usize = 0xf8;
    pub const limitbounds: usize = 0x118;
    pub const limitmethod: usize = 0x12c;
    pub const name: usize = 0x68;
    pub const neckaccessoryoverride: usize = 0x100;
    pub const neckaccessoryoverridestorage: usize = 0x100;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const shoulderaccessoryoverride: usize = 0x108;
    pub const shoulderaccessoryoverridestorage: usize = 0x108;
    pub const waistaccessoryoverride: usize = 0x110;
    pub const waistaccessoryoverridestorage: usize = 0x110;
}
pub mod avataranimationrules {
    pub const animationclipsmode: usize = 0x170;
    pub const animationpacksmode: usize = 0x174;
    pub const archivable: usize = 0x94;
    pub const cheeremoteoverride: usize = 0x98;
    pub const climbanimationoverride: usize = 0xa0;
    pub const climbanimationoverridestorage: usize = 0xa0;
    pub const customclimbanimationenabled: usize = 0x178;
    pub const customclimbanimationid: usize = 0xa8;
    pub const customfallanimationenabled: usize = 0x179;
    pub const customfallanimationid: usize = 0xb0;
    pub const customidlealt1animationenabled: usize = 0x17a;
    pub const customidlealt1animationid: usize = 0xb8;
    pub const customidlealt2animationenabled: usize = 0x17b;
    pub const customidlealt2animationid: usize = 0xc0;
    pub const customidleanimationenabled: usize = 0x17c;
    pub const customidleanimationid: usize = 0xc8;
    pub const customjumpanimationenabled: usize = 0x17d;
    pub const customjumpanimationid: usize = 0xd0;
    pub const customrunanimationenabled: usize = 0x17e;
    pub const customrunanimationid: usize = 0xd8;
    pub const customswimanimationenabled: usize = 0x17f;
    pub const customswimanimationid: usize = 0xe0;
    pub const customswimidleanimationenabled: usize = 0x180;
    pub const customswimidleanimationid: usize = 0xe8;
    pub const customwalkanimationenabled: usize = 0x181;
    pub const customwalkanimationid: usize = 0xf0;
    pub const dance2emoteoverride: usize = 0xf8;
    pub const dance3emoteoverride: usize = 0x100;
    pub const danceemoteoverride: usize = 0x108;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const fallanimationoverride: usize = 0x110;
    pub const fallanimationoverridestorage: usize = 0x110;
    pub const idlealtanimationoverride: usize = 0x118;
    pub const idlealtanimationoverridestorage: usize = 0x118;
    pub const idleanimationoverride: usize = 0x120;
    pub const idleanimationoverridestorage: usize = 0x120;
    pub const jumpanimationoverride: usize = 0x128;
    pub const jumpanimationoverridestorage: usize = 0x128;
    pub const laughemoteoverride: usize = 0x130;
    pub const moodanimationoverride: usize = 0x138;
    pub const moodanimationoverridestorage: usize = 0x138;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const pointemoteoverride: usize = 0x140;
    pub const predictionmode: usize = 0x97;
    pub const runanimationoverride: usize = 0x148;
    pub const runanimationoverridestorage: usize = 0x148;
    pub const sandboxed: usize = 0x94;
    pub const swimanimationoverride: usize = 0x150;
    pub const swimanimationoverridestorage: usize = 0x150;
    pub const swimidleanimationoverride: usize = 0x158;
    pub const swimidleanimationoverridestorage: usize = 0x158;
    pub const walkanimationoverride: usize = 0x160;
    pub const walkanimationoverridestorage: usize = 0x160;
    pub const waveemoteoverride: usize = 0x168;
}
pub mod avatarbodyrules {
    pub const appearancemode: usize = 0x150;
    pub const archivable: usize = 0x94;
    pub const avatartype: usize = 0x154;
    pub const buildmode: usize = 0x158;
    pub const custombodybundleid: usize = 0x98;
    pub const custombodytype: usize = 0x15c;
    pub const custombodytypescale: usize = 0x120;
    pub const custombuildbodytype: usize = 0x120;
    pub const custombuildhead: usize = 0x128;
    pub const custombuildheight: usize = 0x130;
    pub const custombuildproportions: usize = 0x138;
    pub const custombuildwidth: usize = 0x140;
    pub const customeyebrowenabled: usize = 0x164;
    pub const customeyebrowid: usize = 0xa0;
    pub const customeyelashenabled: usize = 0x165;
    pub const customeyelashid: usize = 0xa8;
    pub const customfaceenabled: usize = 0x166;
    pub const customfaceid: usize = 0xb0;
    pub const customheadenabled: usize = 0x167;
    pub const customheadid: usize = 0xb8;
    pub const customheadscale: usize = 0x128;
    pub const customheight: usize = 0x148;
    pub const customheightscale: usize = 0x130;
    pub const customleftarmenabled: usize = 0x168;
    pub const customleftarmid: usize = 0xc0;
    pub const customleftlegenabled: usize = 0x169;
    pub const customleftlegid: usize = 0xc8;
    pub const custommoodenabled: usize = 0x16a;
    pub const custommoodid: usize = 0xd0;
    pub const customproportionsscale: usize = 0x138;
    pub const customrightarmenabled: usize = 0x16b;
    pub const customrightarmid: usize = 0xd8;
    pub const customrightlegenabled: usize = 0x16c;
    pub const customrightlegid: usize = 0xe0;
    pub const customtorsoenabled: usize = 0x16d;
    pub const customtorsoid: usize = 0xe8;
    pub const customwidthscale: usize = 0x140;
    pub const customworldheight: usize = 0x148;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const headoverride: usize = 0xf0;
    pub const headoverridestorage: usize = 0xf0;
    pub const keepplayerhead: usize = 0x16e;
    pub const leftarmoverride: usize = 0xf8;
    pub const leftarmoverridestorage: usize = 0xf8;
    pub const leftlegoverride: usize = 0x100;
    pub const leftlegoverridestorage: usize = 0x100;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const rightarmoverride: usize = 0x108;
    pub const rightarmoverridestorage: usize = 0x108;
    pub const rightlegoverride: usize = 0x110;
    pub const rightlegoverridestorage: usize = 0x110;
    pub const sandboxed: usize = 0x94;
    pub const scalemode: usize = 0x160;
    pub const torsooverride: usize = 0x118;
    pub const torsooverridestorage: usize = 0x118;
}
pub mod avatarchatservice {
    pub const archivable: usize = 0x94;
    pub const clientfeaturesinitialized: usize = 0x108;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod avatarclothingrules {
    pub const archivable: usize = 0x94;
    pub const classicpantsoverride: usize = 0x98;
    pub const classicpantsoverridestorage: usize = 0x98;
    pub const classicshirtoverride: usize = 0xa0;
    pub const classicshirtoverridestorage: usize = 0xa0;
    pub const classictshirtoverride: usize = 0xa8;
    pub const classictshirtoverridestorage: usize = 0xa8;
    pub const clothingmode: usize = 0x164;
    pub const customclassicpantsaccessoryenabled: usize = 0x16c;
    pub const customclassicpantsaccessoryid: usize = 0xb0;
    pub const customclassicshirtsaccessoryenabled: usize = 0x16d;
    pub const customclassicshirtsaccessoryid: usize = 0xb8;
    pub const customclassictshirtsaccessoryenabled: usize = 0x16e;
    pub const customclassictshirtsaccessoryid: usize = 0xc0;
    pub const customclothingmode: usize = 0x168;
    pub const customdressskirtaccessoryenabled: usize = 0x16f;
    pub const customdressskirtaccessoryid: usize = 0xc8;
    pub const customjacketaccessoryenabled: usize = 0x170;
    pub const customjacketaccessoryid: usize = 0xd0;
    pub const customleftshoesaccessoryenabled: usize = 0x171;
    pub const customleftshoesaccessoryid: usize = 0xd8;
    pub const custompantsaccessoryenabled: usize = 0x172;
    pub const custompantsaccessoryid: usize = 0xe0;
    pub const customrightshoesaccessoryenabled: usize = 0x173;
    pub const customrightshoesaccessoryid: usize = 0xe8;
    pub const customshirtaccessoryenabled: usize = 0x174;
    pub const customshirtaccessoryid: usize = 0xf0;
    pub const customshortsaccessoryenabled: usize = 0x175;
    pub const customshortsaccessoryid: usize = 0xf8;
    pub const customsweateraccessoryenabled: usize = 0x176;
    pub const customsweateraccessoryid: usize = 0x100;
    pub const customtshirtaccessoryenabled: usize = 0x177;
    pub const customtshirtaccessoryid: usize = 0x108;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const dressskirtaccessoryoverride: usize = 0x110;
    pub const dressskirtaccessoryoverridestorage: usize = 0x110;
    pub const jacketaccessoryoverride: usize = 0x118;
    pub const jacketaccessoryoverridestorage: usize = 0x118;
    pub const leftshoeaccessoryoverride: usize = 0x120;
    pub const leftshoeaccessoryoverridestorage: usize = 0x120;
    pub const limitbounds: usize = 0x158;
    pub const name: usize = 0x68;
    pub const pantsaccessoryoverride: usize = 0x128;
    pub const pantsaccessoryoverridestorage: usize = 0x128;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const rightshoeaccessoryoverride: usize = 0x130;
    pub const rightshoeaccessoryoverridestorage: usize = 0x130;
    pub const sandboxed: usize = 0x94;
    pub const shirtaccessoryoverride: usize = 0x138;
    pub const shirtaccessoryoverridestorage: usize = 0x138;
    pub const shortsaccessoryoverride: usize = 0x140;
    pub const shortsaccessoryoverridestorage: usize = 0x140;
    pub const sweateraccessoryoverride: usize = 0x148;
    pub const sweateraccessoryoverridestorage: usize = 0x148;
    pub const tshirtaccessoryoverride: usize = 0x150;
    pub const tshirtaccessoryoverridestorage: usize = 0x150;
}
pub mod avatarcollisionrules {
    pub const archivable: usize = 0x94;
    pub const bodypartscollidableondeath: usize = 0xbc;
    pub const collisionmode: usize = 0xb0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const hitandtouchdetectionmode: usize = 0xb8;
    pub const hitboxsize: usize = 0x98;
    pub const legacycollisionmode: usize = 0xb4;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const singlecollidersize: usize = 0xa4;
    pub const touchandquerydetectionmode: usize = 0xb8;
}
pub mod avatarcreationservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod avatareditorservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod avatareffectdescription {
    pub const archivable: usize = 0x94;
    pub const assetid: usize = 0x98;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const effecttype: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod avatarrules {
    pub const archivable: usize = 0x94;
    pub const avatartype: usize = 0x98;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod avatarsettings {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const loaded: usize = 0xcc;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const rulesschemaversion: usize = 0xc8;
    pub const sandboxed: usize = 0x94;
}
pub mod backendreplicatedstorage {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod backendserverscriptservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod backendserverstorage {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod backpack {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod backpackitem {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const levelofdetail: usize = 0x134;
    pub const lodentity: usize = 0xa8;
    pub const modelmeshcframe: usize = 0xf8;
    pub const modelmeshdata: usize = 0xd8;
    pub const modelmeshsize: usize = 0x128;
    pub const modelstreamingmode: usize = 0x138;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const primarypart: usize = 0xb8;
    pub const sandboxed: usize = 0x94;
    pub const scale: usize = 0x13c;
    pub const scalefactor: usize = 0x13c;
    pub const slimanimationtarget: usize = 0xc8;
    pub const slimhash: usize = 0xe0;
    pub const slimnormalizationdata: usize = 0xe8;
    pub const texturecontent: usize = 0x308;
    pub const textureid: usize = 0x308;
    pub const worldpivotdata: usize = 0xf0;
}
pub mod badgeservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod ballsocketconstraint {
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0xf8;
    pub const attachment1: usize = 0x118;
    pub const color: usize = 0xd8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa1;
    pub const enableskinning: usize = 0x170;
    pub const limitsenabled: usize = 0x171;
    pub const maxfrictiontorque: usize = 0x158;
    pub const maxfrictiontorquexml: usize = 0x158;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const radius: usize = 0x15c;
    pub const restitution: usize = 0x160;
    pub const sandboxed: usize = 0x94;
    pub const twistlimitsenabled: usize = 0x172;
    pub const twistlowerangle: usize = 0x164;
    pub const twistupperangle: usize = 0x168;
    pub const upperangle: usize = 0x16c;
    pub const visible: usize = 0xdc;
}
pub mod banhistorypages {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isfinished: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod basecoreguiconfiguration {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod basepart {
    pub const archivable: usize = 0x94;
    pub const audiocancollide: usize = 0x117;
    pub const backparama: usize = 0xa8;
    pub const backparamb: usize = 0xac;
    pub const backsurface: usize = 0xb0;
    pub const backsurfaceinput: usize = 0xb4;
    pub const bottomparama: usize = 0xb8;
    pub const bottomparamb: usize = 0xbc;
    pub const bottomsurface: usize = 0xc0;
    pub const bottomsurfaceinput: usize = 0xc4;
    pub const brickcolor: usize = 0x114;
    pub const castshadow: usize = 0x118;
    pub const color: usize = 0x114;
    pub const color3: usize = 0x114;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const frontparama: usize = 0xc8;
    pub const frontparamb: usize = 0xcc;
    pub const frontsurface: usize = 0xd0;
    pub const frontsurfaceinput: usize = 0xd4;
    pub const leftparama: usize = 0xd8;
    pub const leftparamb: usize = 0xdc;
    pub const leftsurface: usize = 0xe0;
    pub const leftsurfaceinput: usize = 0xe4;
    pub const localtransparencymodifier: usize = 0xe8;
    pub const locked: usize = 0x119;
    pub const massless: usize = 0x11a;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const primitive: usize = 0x168;
    pub const reflectance: usize = 0xec;
    pub const rightparama: usize = 0xf0;
    pub const rightparamb: usize = 0xf4;
    pub const rightsurface: usize = 0xf8;
    pub const rightsurfaceinput: usize = 0xfc;
    pub const sandboxed: usize = 0x94;
    pub const shape: usize = 0x1a9;
    pub const topparama: usize = 0x100;
    pub const topparamb: usize = 0x104;
    pub const topsurface: usize = 0x108;
    pub const topsurfaceinput: usize = 0x10c;
    pub const transparency: usize = 0x110;
}
pub mod baseplayergui {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod baseremoteevent {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod basescript {
    pub const archivable: usize = 0x94;
    pub const cachedremotesource: usize = 0xa0;
    pub const cachedremotesourceloadstate: usize = 0xd0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const disabled: usize = 0x10c;
    pub const enabled: usize = 0x10c;
    pub const hasassociateddrafts: usize = 0xd4;
    pub const isdifferentfromfilesystem: usize = 0xd5;
    pub const isplayerscript: usize = 0xd6;
    pub const linkedsource: usize = 0xe8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const runcontext: usize = 0x108;
    pub const sandboxed: usize = 0x94;
    pub const sandboxedsource: usize = 0xd8;
    pub const scriptguid: usize = 0xb8;
}
pub mod basewrap {
    pub const archivable: usize = 0x94;
    pub const cagemeshcontent: usize = 0xa0;
    pub const cagemeshid: usize = 0xa0;
    pub const cageorigin: usize = 0x130;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const hsrassetid: usize = 0xc8;
    pub const hsrcontent: usize = 0xc8;
    pub const hsrdata: usize = 0x120;
    pub const hsrmeshiddata: usize = 0x128;
    pub const importinprocess: usize = 0x190;
    pub const importorigin: usize = 0x160;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const temporarycagemeshcontent: usize = 0xf0;
    pub const temporarycagemeshid: usize = 0xf0;
}
pub mod beam {
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0x140;
    pub const attachment1: usize = 0x150;
    pub const brightness: usize = 0x160;
    pub const color: usize = 0xe0;
    pub const curvesize0: usize = 0x164;
    pub const curvesize1: usize = 0x168;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x194;
    pub const facecamera: usize = 0x195;
    pub const lightemission: usize = 0x16c;
    pub const lightinfluence: usize = 0x170;
    pub const localtransparencymodifier: usize = 0x174;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const segments: usize = 0x178;
    pub const texture: usize = 0x118;
    pub const texturecontent: usize = 0x118;
    pub const texturelength: usize = 0x17c;
    pub const texturemode: usize = 0x180;
    pub const texturespeed: usize = 0x184;
    pub const transparency: usize = 0xa0;
    pub const width0: usize = 0x188;
    pub const width1: usize = 0x18c;
    pub const zoffset: usize = 0x190;
}
pub mod bevelmesh {
    pub const archivable: usize = 0x94;
    pub const bevel: usize = 0xc4;
    pub const bevel_roundness: usize = 0xc8;
    pub const bulge: usize = 0xcc;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const offset: usize = 0xa0;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const scale: usize = 0xac;
    pub const vertexcolor: usize = 0xb8;
}
pub mod billboardgui {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const active: usize = 0x50c;
    pub const adornee: usize = 0x488;
    pub const alwaysontop: usize = 0x50d;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const brightness: usize = 0x4f0;
    pub const clipsdescendants: usize = 0x50e;
    pub const currentdistance: usize = 0x4f4;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const distancelowerlimit: usize = 0x4f8;
    pub const distancestep: usize = 0x4fc;
    pub const distanceupperlimit: usize = 0x500;
    pub const enabled: usize = 0x260;
    pub const extentsoffset: usize = 0x4b8;
    pub const extentsoffsetworldspace: usize = 0x4c4;
    pub const inputsinkenabled: usize = 0x258;
    pub const isnotoccluded: usize = 0x11d;
    pub const lightinfluence: usize = 0x504;
    pub const maxdistance: usize = 0x508;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const playertohidefrom: usize = 0x498;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const resetonspawn: usize = 0x261;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const sandboxed: usize = 0x94;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const size: usize = 0x4a8;
    pub const sizeoffset: usize = 0x4e8;
    pub const studsoffset: usize = 0x4d0;
    pub const studsoffsetworldspace: usize = 0x4dc;
    pub const tabkeyboardnavigation: usize = 0x262;
    pub const totalgroupscale: usize = 0x118;
    pub const zindexbehavior: usize = 0x25c;
}
pub mod binarystringvalue {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const value: usize = 0xa0;
}
pub mod bindableevent {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod bindablefunction {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod blockmesh {
    pub const archivable: usize = 0x94;
    pub const bevel: usize = 0xc4;
    pub const bevel_roundness: usize = 0xc8;
    pub const bulge: usize = 0xcc;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const offset: usize = 0xa0;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const scale: usize = 0xac;
    pub const vertexcolor: usize = 0xb8;
}
pub mod bloomeffect {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x98;
    pub const intensity: usize = 0x9c;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const size: usize = 0xa0;
    pub const threshold: usize = 0xa4;
}
pub mod blureffect {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const size: usize = 0x9c;
}
pub mod bodyangularvelocity {
    pub const angularvelocity: usize = 0x278;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const maxtorque: usize = 0x284;
    pub const name: usize = 0x68;
    pub const p: usize = 0x290;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod bodycolors {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const headcolor: usize = 0xa8;
    pub const headcolor3: usize = 0xac;
    pub const leftarmcolor: usize = 0xb8;
    pub const leftarmcolor3: usize = 0xbc;
    pub const leftlegcolor: usize = 0xc8;
    pub const leftlegcolor3: usize = 0xcc;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const rightarmcolor: usize = 0xd8;
    pub const rightarmcolor3: usize = 0xdc;
    pub const rightlegcolor: usize = 0xe8;
    pub const rightlegcolor3: usize = 0xec;
    pub const sandboxed: usize = 0x94;
    pub const torsocolor: usize = 0xf8;
    pub const torsocolor3: usize = 0xfc;
}
pub mod bodyforce {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const force: usize = 0x270;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod bodygyro {
    pub const archivable: usize = 0x94;
    pub const cframe: usize = 0x278;
    pub const d: usize = 0x2b4;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const maxtorque: usize = 0x2a8;
    pub const name: usize = 0x68;
    pub const p: usize = 0x2b8;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod bodymover {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod bodypartdescription {
    pub const archivable: usize = 0x94;
    pub const assetid: usize = 0xc0;
    pub const bodypart: usize = 0xd4;
    pub const color: usize = 0xc8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const headshape: usize = 0x98;
    pub const instance: usize = 0xb0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod bodyposition {
    pub const archivable: usize = 0x94;
    pub const d: usize = 0x290;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const maxforce: usize = 0x278;
    pub const name: usize = 0x68;
    pub const p: usize = 0x294;
    pub const parent: usize = 0x60;
    pub const position: usize = 0x284;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod bodythrust {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const force: usize = 0x270;
    pub const location: usize = 0x27c;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod bodyvelocity {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const maxforce: usize = 0x278;
    pub const name: usize = 0x68;
    pub const p: usize = 0x290;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const velocity: usize = 0x284;
}
pub mod bone {
    pub const archivable: usize = 0x94;
    pub const axis: usize = 0xa0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const position: usize = 0xac;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const secondaryaxis: usize = 0xb8;
    pub const transform: usize = 0x168;
    pub const visible: usize = 0xc4;
}
pub mod boolvalue {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const value: usize = 0xa0;
}
pub mod boxhandleadornment {
    pub const adorncullingmode: usize = 0x13c;
    pub const adornee: usize = 0xd8;
    pub const alwaysontop: usize = 0x144;
    pub const archivable: usize = 0x94;
    pub const cframe: usize = 0x100;
    pub const color: usize = 0xc0;
    pub const color3: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const doublesided: usize = 0x19c;
    pub const gizmoreference: usize = 0xf0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const shading: usize = 0x198;
    pub const size: usize = 0x18c;
    pub const sizerelativeoffset: usize = 0x130;
    pub const transparency: usize = 0xcc;
    pub const visible: usize = 0xd0;
    pub const zindex: usize = 0x140;
}
pub mod brickcolorvalue {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const value: usize = 0xa0;
}
pub mod browserservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod bubblechatconfiguration {
    pub const adorneename: usize = 0xa0;
    pub const archivable: usize = 0x94;
    pub const backgroundcolor3: usize = 0xd0;
    pub const backgroundtransparency: usize = 0xb8;
    pub const bubbleduration: usize = 0xf4;
    pub const bubblesspacing: usize = 0xf8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x10c;
    pub const font: usize = 0xc0;
    pub const fontface: usize = 0xc0;
    pub const localplayerstudsoffset: usize = 0xdc;
    pub const maxbubbles: usize = 0xfc;
    pub const maxdistance: usize = 0x100;
    pub const minimizedistance: usize = 0x104;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const tailvisible: usize = 0x10d;
    pub const textcolor3: usize = 0xe8;
    pub const textsize: usize = 0xc8;
    pub const verticalstudsoffset: usize = 0x108;
}
pub mod bubblechatmessageproperties {
    pub const archivable: usize = 0x94;
    pub const backgroundcolor3: usize = 0xf8;
    pub const backgroundtransparency: usize = 0xe0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const fontface: usize = 0xe8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const prefixtext: usize = 0xa8;
    pub const sandboxed: usize = 0x94;
    pub const tailvisible: usize = 0x110;
    pub const text: usize = 0xc0;
    pub const textcolor3: usize = 0x104;
    pub const textsize: usize = 0xf0;
    pub const translation: usize = 0xd8;
}
pub mod bugreporterservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod buoyancysensor {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const fullysubmerged: usize = 0x248;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const touchingsurface: usize = 0x249;
    pub const updatetype: usize = 0x98;
}
pub mod cacheablecontentprovider {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod callingservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod camera {
    pub const archivable: usize = 0x94;
    pub const camerasubject: usize = 0xa8;
    pub const cameratype: usize = 0x118;
    pub const cframe: usize = 0xb8;
    pub const coordinateframe: usize = 0xb8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const diagonalfieldofview: usize = 0x11c;
    pub const fieldofview: usize = 0x120;
    pub const fieldofviewmode: usize = 0x124;
    pub const focus: usize = 0xe8;
    pub const headlocked: usize = 0x144;
    pub const headscale: usize = 0x128;
    pub const imageplanedepth: usize = 0x2cc;
    pub const maxaxisfieldofview: usize = 0x12c;
    pub const name: usize = 0x68;
    pub const nearplanez: usize = 0x130;
    pub const orthographicmode: usize = 0x134;
    pub const orthographicsize: usize = 0x138;
    pub const parent: usize = 0x60;
    pub const position: usize = 0xdc;
    pub const predictionmode: usize = 0x97;
    pub const projectiontype: usize = 0x13c;
    pub const rotation: usize = 0xb8;
    pub const sandboxed: usize = 0x94;
    pub const viewport_height: usize = 0x2c0;
    pub const viewport_width: usize = 0x2bc;
    pub const viewportinsetmax: usize = 0x288;
    pub const viewportinsetmin: usize = 0x280;
    pub const viewportint16: usize = 0x27c;
    pub const viewportrectmax: usize = 0x2bc;
    pub const viewportrectmin: usize = 0x2b4;
    pub const viewportsize: usize = 0x2bc;
    pub const viewportspoof: usize = 0x27c;
    pub const viewstretch: usize = 0x140;
    pub const vrtiltandrollenabled: usize = 0x145;
}
pub mod canvasgroup {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const active: usize = 0x340;
    pub const anchorpoint: usize = 0x2f0;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const automaticsize: usize = 0x2f8;
    pub const backgroundcolor3: usize = 0x2d8;
    pub const backgroundtransparency: usize = 0x2fc;
    pub const bordercolor: usize = 0x2e4;
    pub const bordercolor3: usize = 0x2e4;
    pub const bordermode: usize = 0x300;
    pub const bordersizepixel: usize = 0x304;
    pub const clipsdescendants: usize = 0x341;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const dragbeginconnectioncount: usize = 0x308;
    pub const draggable: usize = 0x342;
    pub const dragstoppedconnectioncount: usize = 0x30c;
    pub const groupcolor3: usize = 0x65c;
    pub const grouptransparency: usize = 0x668;
    pub const guistate: usize = 0x310;
    pub const inputsink: usize = 0x334;
    pub const interactable: usize = 0x343;
    pub const isnotoccluded: usize = 0x11d;
    pub const layoutorder: usize = 0x314;
    pub const mouseenterconnectioncount: usize = 0x318;
    pub const mouseleaveconnectioncount: usize = 0x31c;
    pub const mousemovedconnectioncount: usize = 0x320;
    pub const mousewheelbackwardconnectioncount: usize = 0x324;
    pub const mousewheelforwardconnectioncount: usize = 0x328;
    pub const name: usize = 0x68;
    pub const nextselectiondown: usize = 0x258;
    pub const nextselectionleft: usize = 0x268;
    pub const nextselectionright: usize = 0x278;
    pub const nextselectionup: usize = 0x288;
    pub const parent: usize = 0x60;
    pub const position: usize = 0x2a8;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const resolutionscale: usize = 0x66c;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const rotation: usize = 0x32c;
    pub const sandboxed: usize = 0x94;
    pub const selectable: usize = 0x344;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const selectionimageobject: usize = 0x298;
    pub const selectionorder: usize = 0x330;
    pub const selectionrect2d: usize = 0x2b8;
    pub const sink: usize = 0x334;
    pub const size: usize = 0x2c8;
    pub const sizeconstraint: usize = 0x338;
    pub const totalgroupscale: usize = 0x118;
    pub const visible: usize = 0x345;
    pub const zindex: usize = 0x33c;
}
pub mod capture {
    pub const capturetime: usize = 0x78;
    pub const capturetype: usize = 0x70;
}
pub mod captureservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod capturespages {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isfinished: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod capturesviewconfiguration {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x98;
    pub const name: usize = 0x68;
    pub const open: usize = 0x99;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod catalogpages {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isfinished: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod cframe {
    pub const lookvector: usize = 0x8;
    pub const p: usize = 0x24;
    pub const position: usize = 0x24;
    pub const rightvector: usize = 0x0;
    pub const rotation: usize = 0x0;
    pub const upvector: usize = 0x4;
    pub const x: usize = 0x24;
    pub const xvector: usize = 0x0;
    pub const y: usize = 0x28;
    pub const yvector: usize = 0x4;
    pub const z: usize = 0x2c;
    pub const zvector: usize = 0x8;
}
pub mod cframevalue {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const value: usize = 0xa0;
}
pub mod changehistoryservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod channelselectorsoundeffect {
    pub const archivable: usize = 0x94;
    pub const channel: usize = 0xe8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa4;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const priority: usize = 0xa0;
    pub const sandboxed: usize = 0x94;
}
pub mod channeltabsconfiguration {
    pub const absoluteposition: usize = 0xfc;
    pub const absolutesize: usize = 0x104;
    pub const archivable: usize = 0x94;
    pub const backgroundcolor3: usize = 0xc0;
    pub const backgroundtransparency: usize = 0xa0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x10c;
    pub const fontface: usize = 0xa8;
    pub const hoverbackgroundcolor3: usize = 0xcc;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const selectedtabtextcolor3: usize = 0xd8;
    pub const textcolor3: usize = 0xe4;
    pub const textsize: usize = 0xb0;
    pub const textstrokecolor3: usize = 0xf0;
    pub const textstroketransparency: usize = 0xb8;
}
pub mod characterappearance {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod charactermesh {
    pub const archivable: usize = 0x94;
    pub const basetextureid: usize = 0xb0;
    pub const bodypart: usize = 0x118;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const meshcontent: usize = 0xc8;
    pub const meshid: usize = 0xc8;
    pub const name: usize = 0x68;
    pub const overlaytexturecontent: usize = 0xf0;
    pub const overlaytextureid: usize = 0xf0;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod chat {
    pub const archivable: usize = 0x94;
    pub const bubblechatenabled: usize = 0x108;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isautomigrated: usize = 0x109;
    pub const loaddefaultchat: usize = 0x10a;
    pub const moderationmode: usize = 0xa8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod chatinputbarconfiguration {
    pub const absoluteposition: usize = 0x110;
    pub const absolutepositionwrite: usize = 0x110;
    pub const absolutesize: usize = 0x118;
    pub const absolutesizewrite: usize = 0x118;
    pub const archivable: usize = 0x94;
    pub const autocompleteenabled: usize = 0x124;
    pub const backgroundcolor3: usize = 0xe0;
    pub const backgroundtransparency: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x125;
    pub const fontface: usize = 0xc8;
    pub const isfocused: usize = 0x126;
    pub const isfocusedwrite: usize = 0x126;
    pub const keyboardkeycode: usize = 0x120;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const placeholdercolor3: usize = 0xec;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const targettextchannel: usize = 0xa0;
    pub const textbox: usize = 0xb0;
    pub const textcolor3: usize = 0xf8;
    pub const textsize: usize = 0xd0;
    pub const textstrokecolor3: usize = 0x104;
    pub const textstroketransparency: usize = 0xd8;
}
pub mod chatwindowconfiguration {
    pub const absoluteposition: usize = 0xe4;
    pub const absolutepositionwrite: usize = 0xe4;
    pub const absolutesize: usize = 0xec;
    pub const absolutesizewrite: usize = 0xec;
    pub const archivable: usize = 0x94;
    pub const backgroundcolor3: usize = 0xc0;
    pub const backgroundtransparency: usize = 0xa0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x108;
    pub const fontface: usize = 0xa8;
    pub const heightscale: usize = 0xf4;
    pub const horizontalalignment: usize = 0xf8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const textchanneldisplaymode: usize = 0xfc;
    pub const textcolor3: usize = 0xcc;
    pub const textsize: usize = 0xb0;
    pub const textstrokecolor3: usize = 0xd8;
    pub const textstroketransparency: usize = 0xb8;
    pub const verticalalignment: usize = 0x100;
    pub const widthscale: usize = 0x104;
}
pub mod chatwindowmessageproperties {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const fontface: usize = 0xf0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const prefixtext: usize = 0xa8;
    pub const prefixtextproperties: usize = 0xe0;
    pub const sandboxed: usize = 0x94;
    pub const text: usize = 0xc0;
    pub const textcolor3: usize = 0x100;
    pub const textsize: usize = 0x118;
    pub const textstrokecolor3: usize = 0x10c;
    pub const textstroketransparency: usize = 0xf8;
    pub const translation: usize = 0xd8;
}
pub mod childrenholder {
    pub const begin: usize = 0x0;
    pub const end: usize = 0x8;
}
pub mod chorussoundeffect {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const depth: usize = 0xe0;
    pub const enabled: usize = 0xa4;
    pub const mix: usize = 0xe4;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const priority: usize = 0xa0;
    pub const rate: usize = 0xe8;
    pub const sandboxed: usize = 0x94;
}
pub mod classdescriptor {
    pub const classname: usize = 0x8;
    pub const propertydescriptors: usize = 0x40;
}
pub mod clickdetector {
    pub const archivable: usize = 0x94;
    pub const cursoricon: usize = 0xa0;
    pub const cursoriconcontent: usize = 0xa0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const maxactivationdistance: usize = 0xc8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod clientreplicator {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod clientstorageservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod climbcontroller {
    pub const accelerationtime: usize = 0xc0;
    pub const active: usize = 0xa4;
    pub const archivable: usize = 0x94;
    pub const balancemaxtorque: usize = 0xc4;
    pub const balancerigidityenabled: usize = 0xa5;
    pub const balancespeed: usize = 0xc8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const movemaxforce: usize = 0xcc;
    pub const movespeedfactor: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod clothing {
    pub const archivable: usize = 0x94;
    pub const color3: usize = 0xf8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const outfit1: usize = 0xa8;
    pub const outfit1content: usize = 0xa8;
    pub const outfit2: usize = 0xd0;
    pub const outfit2content: usize = 0xd0;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod cloudclientservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const iscloudclient: usize = 0xb8;
    pub const isrobloxrealityenvironment: usize = 0xb9;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const robloxrealityfilterenabled: usize = 0xba;
    pub const sandboxed: usize = 0x94;
    pub const sessiontimelimit: usize = 0xb0;
}
pub mod cloudlocalizationtable {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const developmentlanguage: usize = 0xa0;
    pub const isexemptfromugcanalytics: usize = 0xc8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const root: usize = 0xb8;
    pub const sandboxed: usize = 0x94;
    pub const sourcelocaleid: usize = 0xa0;
}
pub mod clouds {
    pub const archivable: usize = 0x94;
    pub const cover: usize = 0xa4;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const density: usize = 0xa8;
    pub const enabled: usize = 0xac;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod clusterpacketcache {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod collectionservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod color3 {
    pub const b: usize = 0x8;
    pub const g: usize = 0x4;
    pub const r: usize = 0x0;
}
pub mod color3value {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const value: usize = 0xa0;
}
pub mod colorcorrectioneffect {
    pub const archivable: usize = 0x94;
    pub const brightness: usize = 0xd4;
    pub const colorlutintensity: usize = 0xd8;
    pub const contrast: usize = 0xdc;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const saturation: usize = 0xe0;
    pub const tintcolor: usize = 0xc8;
}
pub mod colorgradingeffect {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const tonemapperpreset: usize = 0x9c;
}
pub mod commerceservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod compositevaluecurve {
    pub const archivable: usize = 0x94;
    pub const curvetype: usize = 0x98;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod compressorsoundeffect {
    pub const archivable: usize = 0x94;
    pub const attack: usize = 0xf0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa4;
    pub const gainmakeup: usize = 0xf4;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const priority: usize = 0xa0;
    pub const ratio: usize = 0xf8;
    pub const release: usize = 0xfc;
    pub const sandboxed: usize = 0x94;
    pub const sidechain: usize = 0xe0;
    pub const threshold: usize = 0x100;
}
pub mod conehandleadornment {
    pub const adorncullingmode: usize = 0x13c;
    pub const adornee: usize = 0xd8;
    pub const alwaysontop: usize = 0x144;
    pub const archivable: usize = 0x94;
    pub const cframe: usize = 0x100;
    pub const color: usize = 0xc0;
    pub const color3: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const doublesided: usize = 0x198;
    pub const gizmoreference: usize = 0xf0;
    pub const height: usize = 0x18c;
    pub const hollow: usize = 0x199;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const radius: usize = 0x190;
    pub const sandboxed: usize = 0x94;
    pub const shading: usize = 0x194;
    pub const sizerelativeoffset: usize = 0x130;
    pub const transparency: usize = 0xcc;
    pub const visible: usize = 0xd0;
    pub const zindex: usize = 0x140;
}
pub mod configservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod configsnapshot {
    pub const error: usize = 0x60;
}
pub mod configuration {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod configureserverservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod connectivityservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const networkstatus: usize = 0xa4;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod constraint {
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0xf8;
    pub const attachment1: usize = 0x118;
    pub const color: usize = 0xd8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa1;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const visible: usize = 0xdc;
}
pub mod contentprovider {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const requestqueuesize: usize = 0x1a0;
    pub const sandboxed: usize = 0x94;
}
pub mod contextactionservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod controller {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod controllerbase {
    pub const active: usize = 0xa4;
    pub const archivable: usize = 0x94;
    pub const balancerigidityenabled: usize = 0xa5;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const movespeedfactor: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod controllermanager {
    pub const activecontroller: usize = 0xa0;
    pub const archivable: usize = 0x94;
    pub const basemovespeed: usize = 0x104;
    pub const baseturnspeed: usize = 0x108;
    pub const climbsensor: usize = 0xb0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const facingdirection: usize = 0xe0;
    pub const groundsensor: usize = 0xc0;
    pub const movingdirection: usize = 0xec;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const rootpart: usize = 0xd0;
    pub const sandboxed: usize = 0x94;
    pub const updirection: usize = 0xf8;
}
pub mod controllerpartsensor {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const laddersearchheight: usize = 0x294;
    pub const laddersearchoffset: usize = 0x298;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const searchdistance: usize = 0x29c;
    pub const sensedmaterial: usize = 0x2a0;
    pub const sensedpart: usize = 0x248;
    pub const sensormode: usize = 0x2a4;
    pub const updatetype: usize = 0x98;
}
pub mod controllersensor {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const updatetype: usize = 0x98;
}
pub mod controllerservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod controlstate {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const owner: usize = 0xb0;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const stateschema: usize = 0xa8;
}
pub mod cookiesservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod coregui {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const selectionimageobject: usize = 0x148;
}
pub mod coreguiconfiguration {
    pub const archivable: usize = 0x94;
    pub const capturesviewconfiguration: usize = 0xa8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const playerlistconfiguration: usize = 0xb8;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const selfviewconfiguration: usize = 0xc8;
}
pub mod corepackages {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod corescript {
    pub const archivable: usize = 0x94;
    pub const cachedremotesource: usize = 0xa0;
    pub const cachedremotesourceloadstate: usize = 0xd0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const disabled: usize = 0x10c;
    pub const enabled: usize = 0x10c;
    pub const hasassociateddrafts: usize = 0xd4;
    pub const isdifferentfromfilesystem: usize = 0xd5;
    pub const isplayerscript: usize = 0xd6;
    pub const linkedsource: usize = 0xe8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const runcontext: usize = 0x108;
    pub const sandboxed: usize = 0x94;
    pub const sandboxedsource: usize = 0xd8;
    pub const scriptguid: usize = 0xb8;
}
pub mod corescriptsyncservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod cornerwedgepart {
    pub const archivable: usize = 0x94;
    pub const audiocancollide: usize = 0x117;
    pub const backparama: usize = 0xa8;
    pub const backparamb: usize = 0xac;
    pub const backsurface: usize = 0xb0;
    pub const backsurfaceinput: usize = 0xb4;
    pub const bottomparama: usize = 0xb8;
    pub const bottomparamb: usize = 0xbc;
    pub const bottomsurface: usize = 0xc0;
    pub const bottomsurfaceinput: usize = 0xc4;
    pub const brickcolor: usize = 0x114;
    pub const castshadow: usize = 0x118;
    pub const color: usize = 0x114;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const frontparama: usize = 0xc8;
    pub const frontparamb: usize = 0xcc;
    pub const frontsurface: usize = 0xd0;
    pub const frontsurfaceinput: usize = 0xd4;
    pub const leftparama: usize = 0xd8;
    pub const leftparamb: usize = 0xdc;
    pub const leftsurface: usize = 0xe0;
    pub const leftsurfaceinput: usize = 0xe4;
    pub const localtransparencymodifier: usize = 0xe8;
    pub const locked: usize = 0x119;
    pub const massless: usize = 0x11a;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const reflectance: usize = 0xec;
    pub const rightparama: usize = 0xf0;
    pub const rightparamb: usize = 0xf4;
    pub const rightsurface: usize = 0xf8;
    pub const rightsurfaceinput: usize = 0xfc;
    pub const sandboxed: usize = 0x94;
    pub const topparama: usize = 0x100;
    pub const topparamb: usize = 0x104;
    pub const topsurface: usize = 0x108;
    pub const topsurfaceinput: usize = 0x10c;
    pub const transparency: usize = 0x110;
}
pub mod creatorstoreservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod csgdictionaryservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod curveanimation {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const guid: usize = 0xa4;
    pub const guidbinarystring: usize = 0xa4;
    pub const r#loop: usize = 0xb4;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const priority: usize = 0xa0;
    pub const sandboxed: usize = 0x94;
}
pub mod customevent {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const persistedcurrentvalue: usize = 0x98;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod customeventreceiver {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const source: usize = 0xa0;
}
pub mod customfacecontrols {
    pub const archivable: usize = 0x94;
    pub const chinraiser: usize = 0xc0;
    pub const chinraiserupperlip: usize = 0xc4;
    pub const corrugator: usize = 0xc8;
    pub const customcontrolnames: usize = 0x268;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const eyeslookdown: usize = 0xcc;
    pub const eyeslookleft: usize = 0xd0;
    pub const eyeslookright: usize = 0xd4;
    pub const eyeslookup: usize = 0xd8;
    pub const flatpucker: usize = 0xdc;
    pub const funneler: usize = 0xe0;
    pub const internaloverridefacsdata: usize = 0xa0;
    pub const jawdrop: usize = 0xe4;
    pub const jawleft: usize = 0xe8;
    pub const jawright: usize = 0xec;
    pub const leftbrowlowerer: usize = 0xf0;
    pub const leftcheekpuff: usize = 0xf4;
    pub const leftcheekraiser: usize = 0xf8;
    pub const leftdimpler: usize = 0xfc;
    pub const lefteyeclosed: usize = 0x100;
    pub const lefteyeupperlidraiser: usize = 0x104;
    pub const leftinnerbrowraiser: usize = 0x108;
    pub const leftlipcornerdown: usize = 0x10c;
    pub const leftlipcornerpuller: usize = 0x110;
    pub const leftlipstretcher: usize = 0x114;
    pub const leftlowerlipdepressor: usize = 0x118;
    pub const leftnosewrinkler: usize = 0x11c;
    pub const leftouterbrowraiser: usize = 0x120;
    pub const leftupperlipraiser: usize = 0x124;
    pub const lippresser: usize = 0x128;
    pub const lipstogether: usize = 0x12c;
    pub const lowerlipsuck: usize = 0x130;
    pub const mouthleft: usize = 0x134;
    pub const mouthright: usize = 0x138;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const pucker: usize = 0x13c;
    pub const rightbrowlowerer: usize = 0x140;
    pub const rightcheekpuff: usize = 0x144;
    pub const rightcheekraiser: usize = 0x148;
    pub const rightdimpler: usize = 0x14c;
    pub const righteyeclosed: usize = 0x150;
    pub const righteyeupperlidraiser: usize = 0x154;
    pub const rightinnerbrowraiser: usize = 0x158;
    pub const rightlipcornerdown: usize = 0x15c;
    pub const rightlipcornerpuller: usize = 0x160;
    pub const rightlipstretcher: usize = 0x164;
    pub const rightlowerlipdepressor: usize = 0x168;
    pub const rightnosewrinkler: usize = 0x16c;
    pub const rightouterbrowraiser: usize = 0x170;
    pub const rightupperlipraiser: usize = 0x174;
    pub const sandboxed: usize = 0x94;
    pub const tonguedown: usize = 0x178;
    pub const tongueout: usize = 0x17c;
    pub const tongueup: usize = 0x180;
    pub const upperlipsuck: usize = 0x184;
}
pub mod customlog {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod customsoundeffect {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa4;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const priority: usize = 0xa0;
    pub const sandboxed: usize = 0x94;
}
pub mod cylinderhandleadornment {
    pub const adorncullingmode: usize = 0x13c;
    pub const adornee: usize = 0xd8;
    pub const alwaysontop: usize = 0x144;
    pub const angle: usize = 0x18c;
    pub const archivable: usize = 0x94;
    pub const cframe: usize = 0x100;
    pub const color: usize = 0xc0;
    pub const color3: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const doublesided: usize = 0x1a0;
    pub const gizmoreference: usize = 0xf0;
    pub const height: usize = 0x190;
    pub const innerradius: usize = 0x194;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const radius: usize = 0x198;
    pub const sandboxed: usize = 0x94;
    pub const shading: usize = 0x19c;
    pub const sizerelativeoffset: usize = 0x130;
    pub const transparency: usize = 0xcc;
    pub const visible: usize = 0xd0;
    pub const zindex: usize = 0x140;
}
pub mod cylindermesh {
    pub const archivable: usize = 0x94;
    pub const bevel: usize = 0xc4;
    pub const bevel_roundness: usize = 0xc8;
    pub const bulge: usize = 0xcc;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const offset: usize = 0xa0;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const scale: usize = 0xac;
    pub const vertexcolor: usize = 0xb8;
}
pub mod cylindricalconstraint {
    pub const actuatortype: usize = 0x158;
    pub const angularactuatortype: usize = 0x1b8;
    pub const angularlimitsenabled: usize = 0x1e8;
    pub const angularresponsiveness: usize = 0x1bc;
    pub const angularrestitution: usize = 0x1c0;
    pub const angularspeed: usize = 0x1c4;
    pub const angularvelocity: usize = 0x1c8;
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0xf8;
    pub const attachment1: usize = 0x118;
    pub const color: usize = 0xd8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa1;
    pub const inclinationangle: usize = 0x1cc;
    pub const limitsenabled: usize = 0x188;
    pub const linearresponsiveness: usize = 0x15c;
    pub const lowerangle: usize = 0x1d0;
    pub const lowerlimit: usize = 0x160;
    pub const motormaxacceleration: usize = 0x164;
    pub const motormaxangularacceleration: usize = 0x1d4;
    pub const motormaxforce: usize = 0x168;
    pub const motormaxtorque: usize = 0x1d8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const restitution: usize = 0x16c;
    pub const rotationaxisvisible: usize = 0x1e9;
    pub const sandboxed: usize = 0x94;
    pub const servomaxforce: usize = 0x170;
    pub const servomaxtorque: usize = 0x1dc;
    pub const size: usize = 0x174;
    pub const softlockangularservouponreachingtarget: usize = 0x1ea;
    pub const softlockservouponreachingtarget: usize = 0x189;
    pub const speed: usize = 0x178;
    pub const targetangle: usize = 0x1e0;
    pub const targetposition: usize = 0x17c;
    pub const upperangle: usize = 0x1e4;
    pub const upperlimit: usize = 0x180;
    pub const velocity: usize = 0x184;
    pub const visible: usize = 0xdc;
}
pub mod datamodel {
    pub const archivable: usize = 0x94;
    pub const creatorid: usize = 0x180;
    pub const creatortype: usize = 0x1a0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const environment: usize = 0xf0;
    pub const forcer15: usize = 0x1b0;
    pub const gameid: usize = 0x188;
    pub const geargenresetting: usize = 0x74c;
    pub const genre: usize = 0x1a4;
    pub const issfflagsloaded: usize = 0x1b1;
    pub const jobid: usize = 0x108;
    pub const matchmakingtype: usize = 0x1a8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const placeid: usize = 0x190;
    pub const placeversion: usize = 0x1ac;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const serverregion: usize = 0x120;
    pub const workspace: usize = 0x150;
}
pub mod datamodelchangelogservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod datamodeldiff {
}
pub mod datamodelmesh {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const offset: usize = 0xa0;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const scale: usize = 0xac;
    pub const vertexcolor: usize = 0xb8;
}
pub mod datamodelsession {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const sessionid: usize = 0x98;
}
pub mod datastore {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod datastoregetoptions {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const usecache: usize = 0x98;
}
pub mod datastoreincrementoptions {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod datastoreinfo {
    pub const archivable: usize = 0x94;
    pub const createdtime: usize = 0xb0;
    pub const datacost: usize = 0xb0;
    pub const datastorename: usize = 0x98;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const updatedtime: usize = 0xb8;
}
pub mod datastorekey {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const keyname: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod datastorekeyinfo {
    pub const archivable: usize = 0x94;
    pub const createdtime: usize = 0xb0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const updatedtime: usize = 0xb8;
    pub const version: usize = 0x98;
}
pub mod datastorekeypages {
    pub const archivable: usize = 0x94;
    pub const cursor: usize = 0xb0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isfinished: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod datastorelistingpages {
    pub const archivable: usize = 0x94;
    pub const cursor: usize = 0xb0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isfinished: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod datastoreobjectversioninfo {
    pub const archivable: usize = 0x94;
    pub const createdtime: usize = 0xb0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isdeleted: usize = 0xb8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const version: usize = 0x98;
}
pub mod datastoreoptions {
    pub const allscopes: usize = 0x98;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod datastorepages {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isfinished: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod datastoreservice {
    pub const archivable: usize = 0x94;
    pub const automaticretry: usize = 0xb0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const legacynamingscheme: usize = 0xb1;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod datastoresetoptions {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod datastoreversionpages {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isfinished: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod debris {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const maxitems: usize = 0xb0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod debuggerbreakpoint {
    pub const archivable: usize = 0x94;
    pub const condition: usize = 0xa8;
    pub const continueexecution: usize = 0xa4;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const iscontextdependentbreakpoint: usize = 0xa6;
    pub const isenabled: usize = 0xa5;
    pub const line: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod debuggermanager {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const debuggingenabled: usize = 0xa1;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod debuggerwatch {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const expression: usize = 0xb8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod debugsettings {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod decal {
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x240;
    pub const color3: usize = 0x1f8;
    pub const colormap: usize = 0x190;
    pub const colormapcontent: usize = 0x190;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const emissivemaskcontent: usize = 0xc8;
    pub const emissivestrength: usize = 0x220;
    pub const emissivetint: usize = 0x204;
    pub const face: usize = 0x98;
    pub const localizedtexturecontent: usize = 0xf0;
    pub const localtransparencymodifier: usize = 0x224;
    pub const metalnessmap: usize = 0x118;
    pub const metalnessmapcontent: usize = 0x118;
    pub const name: usize = 0x68;
    pub const normalmap: usize = 0x140;
    pub const normalmapcontent: usize = 0x140;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const resamplemode: usize = 0x228;
    pub const rotation: usize = 0x22c;
    pub const roughnessmap: usize = 0x168;
    pub const roughnessmapcontent: usize = 0x168;
    pub const sandboxed: usize = 0x94;
    pub const shiny: usize = 0x230;
    pub const specular: usize = 0x234;
    pub const texture: usize = 0x190;
    pub const texturecontent: usize = 0x190;
    pub const texturepack: usize = 0x1b8;
    pub const texturepackcontent: usize = 0x1b8;
    pub const texturepackmetadata: usize = 0x1e0;
    pub const transparency: usize = 0x238;
    pub const uvoffset: usize = 0x210;
    pub const uvscale: usize = 0x218;
    pub const zindex: usize = 0x23c;
}
pub mod deferredassetmanagerservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const joiningplaceid: usize = 0xb0;
    pub const joininguniverseid: usize = 0xb8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const pregameloadingscreenonly: usize = 0xc0;
    pub const sandboxed: usize = 0x94;
}
pub mod depthoffieldeffect {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x98;
    pub const farintensity: usize = 0x9c;
    pub const focusdistance: usize = 0xa0;
    pub const infocusradius: usize = 0xa4;
    pub const name: usize = 0x68;
    pub const nearintensity: usize = 0xa8;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod descriptor {
    pub const name: usize = 0x8;
}
pub mod descriptors {
    pub const kworldrootfindpartonraywithignorelistdescriptorrva: usize = 0x774a3c0;
    pub const kworldrootfindpartonraywithignorelistdescriptorrvaboundfn: usize = 0x5db0078;
    pub const kworldrootraycastdescriptorrva: usize = 0x77497e8;
    pub const kworldrootraycastdescriptorrvaboundfn: usize = 0x5db4e70;
}
pub mod designfoundationsservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod devicedisplayservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod deviceidservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod dialog {
    pub const archivable: usize = 0x94;
    pub const behaviortype: usize = 0xd4;
    pub const conversationdistance: usize = 0xd8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const goodbyechoiceactive: usize = 0xe8;
    pub const goodbyedialog: usize = 0x98;
    pub const initialprompt: usize = 0xb0;
    pub const inuse: usize = 0xe9;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const purpose: usize = 0xdc;
    pub const sandboxed: usize = 0x94;
    pub const tone: usize = 0xe0;
    pub const triggerdistance: usize = 0xe4;
    pub const triggeroffset: usize = 0xc8;
}
pub mod dialogchoice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const goodbyechoiceactive: usize = 0xe8;
    pub const goodbyedialog: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const responsedialog: usize = 0xb8;
    pub const sandboxed: usize = 0x94;
    pub const userdialog: usize = 0xd0;
}
pub mod digitsrigdescription {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const index1: usize = 0x98;
    pub const index1tposeadjustment: usize = 0x188;
    pub const index2: usize = 0xa8;
    pub const index2tposeadjustment: usize = 0x1b8;
    pub const index3: usize = 0xb8;
    pub const index3tposeadjustment: usize = 0x1e8;
    pub const indexrange: usize = 0x458;
    pub const indexsize: usize = 0x494;
    pub const middle1: usize = 0xc8;
    pub const middle1tposeadjustment: usize = 0x218;
    pub const middle2: usize = 0xd8;
    pub const middle2tposeadjustment: usize = 0x248;
    pub const middle3: usize = 0xe8;
    pub const middle3tposeadjustment: usize = 0x278;
    pub const middlerange: usize = 0x464;
    pub const middlesize: usize = 0x498;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const pinky1: usize = 0xf8;
    pub const pinky1tposeadjustment: usize = 0x2a8;
    pub const pinky2: usize = 0x108;
    pub const pinky2tposeadjustment: usize = 0x2d8;
    pub const pinky3: usize = 0x118;
    pub const pinky3tposeadjustment: usize = 0x308;
    pub const pinkyrange: usize = 0x470;
    pub const pinkysize: usize = 0x49c;
    pub const predictionmode: usize = 0x97;
    pub const ring1: usize = 0x128;
    pub const ring1tposeadjustment: usize = 0x338;
    pub const ring2: usize = 0x138;
    pub const ring2tposeadjustment: usize = 0x368;
    pub const ring3: usize = 0x148;
    pub const ring3tposeadjustment: usize = 0x398;
    pub const ringrange: usize = 0x47c;
    pub const ringsize: usize = 0x4a0;
    pub const sandboxed: usize = 0x94;
    pub const side: usize = 0x4a4;
    pub const thumb1: usize = 0x158;
    pub const thumb1tposeadjustment: usize = 0x3c8;
    pub const thumb2: usize = 0x168;
    pub const thumb2tposeadjustment: usize = 0x3f8;
    pub const thumb3: usize = 0x178;
    pub const thumb3tposeadjustment: usize = 0x428;
    pub const thumbrange: usize = 0x488;
    pub const thumbsize: usize = 0x4a8;
}
pub mod displaywakelock {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod distortionsoundeffect {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa4;
    pub const level: usize = 0xe0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const priority: usize = 0xa0;
    pub const sandboxed: usize = 0x94;
}
pub mod dockwidgetplugingui {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x260;
    pub const hostwidgetwasrestored: usize = 0x5a8;
    pub const inputsinkenabled: usize = 0x258;
    pub const isnotoccluded: usize = 0x11d;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const plugin: usize = 0x488;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const resetonspawn: usize = 0x261;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const sandboxed: usize = 0x94;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const tabkeyboardnavigation: usize = 0x262;
    pub const title: usize = 0x560;
    pub const totalgroupscale: usize = 0x118;
    pub const zindexbehavior: usize = 0x25c;
}
pub mod doubleconstrainedvalue {
    pub const archivable: usize = 0x94;
    pub const constrainedvalue: usize = 0xb0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const maxvalue: usize = 0xa0;
    pub const minvalue: usize = 0xa8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const value: usize = 0xb0;
}
pub mod dragdetector {
    pub const activatedcursoricon: usize = 0x170;
    pub const activatedcursoriconcontent: usize = 0x170;
    pub const applyatcenterofmass: usize = 0x288;
    pub const archivable: usize = 0x94;
    pub const axis: usize = 0x218;
    pub const cursoricon: usize = 0xa0;
    pub const cursoriconcontent: usize = 0xa0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const dragframe: usize = 0x1b8;
    pub const dragstyle: usize = 0x254;
    pub const enabled: usize = 0x289;
    pub const gamepadmodeswitchkeycode: usize = 0x258;
    pub const keyboardmodeswitchkeycode: usize = 0x25c;
    pub const maxactivationdistance: usize = 0xc8;
    pub const maxdragangle: usize = 0x260;
    pub const maxdragtranslation: usize = 0x224;
    pub const maxforce: usize = 0x264;
    pub const maxtorque: usize = 0x268;
    pub const mindragangle: usize = 0x26c;
    pub const mindragtranslation: usize = 0x230;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const permissionpolicy: usize = 0x270;
    pub const physicaldragclickedpart: usize = 0x198;
    pub const physicaldraghitpoint: usize = 0x23c;
    pub const physicaldragisinvr: usize = 0x28a;
    pub const physicaldragtargetframe: usize = 0x1e8;
    pub const predictionmode: usize = 0x97;
    pub const referenceinstance: usize = 0x1a8;
    pub const responsestyle: usize = 0x274;
    pub const responsiveness: usize = 0x278;
    pub const runlocally: usize = 0x28b;
    pub const sandboxed: usize = 0x94;
    pub const secondaryaxis: usize = 0x248;
    pub const trackballradialpullfactor: usize = 0x27c;
    pub const trackballrollfactor: usize = 0x280;
    pub const vrswitchkeycode: usize = 0x284;
}
pub mod dragger {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod dynamicrotate {
    pub const active: usize = 0x130;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod echosoundeffect {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const delay: usize = 0xe0;
    pub const drylevel: usize = 0xe4;
    pub const enabled: usize = 0xa4;
    pub const feedback: usize = 0xe8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const priority: usize = 0xa0;
    pub const sandboxed: usize = 0x94;
    pub const wetlevel: usize = 0xec;
}
pub mod editableimage {
    pub const imageholder: usize = 0x60;
    pub const isreplicatedcopy: usize = 0xc0;
    pub const size: usize = 0xec;
}
pub mod editablemesh {
    pub const editablemeshdataholder: usize = 0x60;
    pub const fixedsize: usize = 0xc0;
    pub const isreplicatedcopy: usize = 0xc1;
}
pub mod editableservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const editablestatus: usize = 0xb0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod encodingservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod equalizersoundeffect {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa4;
    pub const highgain: usize = 0xe0;
    pub const lowgain: usize = 0xe4;
    pub const midgain: usize = 0xe8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const priority: usize = 0xa0;
    pub const sandboxed: usize = 0x94;
}
pub mod eulerrotationcurve {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const rotationorder: usize = 0x98;
    pub const sandboxed: usize = 0x94;
}
pub mod eventingestservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod examplev2service {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod experienceauthservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod experienceinviteoptions {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const invitemessageid: usize = 0x98;
    pub const inviteuser: usize = 0xe0;
    pub const launchdata: usize = 0xb0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const promptmessage: usize = 0xc8;
    pub const sandboxed: usize = 0x94;
}
pub mod experiencenotificationservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod experienceservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod experiencestatecaptureservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const hiddenselectionenabled: usize = 0xa8;
    pub const isinbackground: usize = 0xa9;
    pub const isincapturemode: usize = 0xaa;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const selectionmode: usize = 0xa4;
}
pub mod experiencestaterecordingservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isserverdatamodelrecorderactive: usize = 0xb8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod explosion {
    pub const archivable: usize = 0x94;
    pub const blastpressure: usize = 0xa4;
    pub const blastradius: usize = 0xa8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const destroyjointradiuspercent: usize = 0xac;
    pub const explosiontype: usize = 0xb0;
    pub const localtransparencymodifier: usize = 0xb4;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const timescale: usize = 0xb8;
    pub const visible: usize = 0xbc;
}
pub mod externalidentityservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod faceanimatorservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod facecontrols {
    pub const archivable: usize = 0x94;
    pub const chinraiser: usize = 0xc0;
    pub const chinraiserupperlip: usize = 0xc4;
    pub const corrugator: usize = 0xc8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const eyeslookdown: usize = 0xcc;
    pub const eyeslookleft: usize = 0xd0;
    pub const eyeslookright: usize = 0xd4;
    pub const eyeslookup: usize = 0xd8;
    pub const flatpucker: usize = 0xdc;
    pub const funneler: usize = 0xe0;
    pub const internaloverridefacsdata: usize = 0xa0;
    pub const jawdrop: usize = 0xe4;
    pub const jawleft: usize = 0xe8;
    pub const jawright: usize = 0xec;
    pub const leftbrowlowerer: usize = 0xf0;
    pub const leftcheekpuff: usize = 0xf4;
    pub const leftcheekraiser: usize = 0xf8;
    pub const leftdimpler: usize = 0xfc;
    pub const lefteyeclosed: usize = 0x100;
    pub const lefteyeupperlidraiser: usize = 0x104;
    pub const leftinnerbrowraiser: usize = 0x108;
    pub const leftlipcornerdown: usize = 0x10c;
    pub const leftlipcornerpuller: usize = 0x110;
    pub const leftlipstretcher: usize = 0x114;
    pub const leftlowerlipdepressor: usize = 0x118;
    pub const leftnosewrinkler: usize = 0x11c;
    pub const leftouterbrowraiser: usize = 0x120;
    pub const leftupperlipraiser: usize = 0x124;
    pub const lippresser: usize = 0x128;
    pub const lipstogether: usize = 0x12c;
    pub const lowerlipsuck: usize = 0x130;
    pub const mouthleft: usize = 0x134;
    pub const mouthright: usize = 0x138;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const pucker: usize = 0x13c;
    pub const rightbrowlowerer: usize = 0x140;
    pub const rightcheekpuff: usize = 0x144;
    pub const rightcheekraiser: usize = 0x148;
    pub const rightdimpler: usize = 0x14c;
    pub const righteyeclosed: usize = 0x150;
    pub const righteyeupperlidraiser: usize = 0x154;
    pub const rightinnerbrowraiser: usize = 0x158;
    pub const rightlipcornerdown: usize = 0x15c;
    pub const rightlipcornerpuller: usize = 0x160;
    pub const rightlipstretcher: usize = 0x164;
    pub const rightlowerlipdepressor: usize = 0x168;
    pub const rightnosewrinkler: usize = 0x16c;
    pub const rightouterbrowraiser: usize = 0x170;
    pub const rightupperlipraiser: usize = 0x174;
    pub const sandboxed: usize = 0x94;
    pub const tonguedown: usize = 0x178;
    pub const tongueout: usize = 0x17c;
    pub const tongueup: usize = 0x180;
    pub const upperlipsuck: usize = 0x184;
}
pub mod faceinstance {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const face: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod facialageestimationservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod facialanimationstreamingservicestats {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod facialanimationstreamingservicev2 {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const servicestate: usize = 0xb0;
}
pub mod facialanimationstreamingsubsessionstats {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod fakedatamodel {
    pub const realdatamodel: usize = 0x1f0;
}
pub mod fastlog {
    pub const abusereport: usize = 0x73cc618;
    pub const adaptiveconfig: usize = 0x7403da8;
    pub const adcontentloaderlog: usize = 0x739a118;
    pub const adguilog: usize = 0x739a200;
    pub const adopportunitytracker: usize = 0x739a3a8;
    pub const adornablelifetime: usize = 0x73e1188;
    pub const adornrenderstats: usize = 0x73e1198;
    pub const adornvb: usize = 0x73e11d8;
    pub const adscache: usize = 0x7399e08;
    pub const adservice: usize = 0x739a430;
    pub const adslifecyclemanager: usize = 0x739aa98;
    pub const adstelemetrylogs: usize = 0x739ac50;
    pub const aerodynamicslogs: usize = 0x73a5df8;
    pub const agecheck: usize = 0x73e3e00;
    pub const always: usize = 0x7424a10;
    pub const analyticsdeferredephemeralreportingdiagnostic: usize = 0x73791c8;
    pub const analyticsdeferredreporterdiagnostic: usize = 0x7379228;
    pub const analyticslog: usize = 0x73791f0;
    pub const analyticsservice: usize = 0x73e0b08;
    pub const android: usize = 0x7378dc8;
    pub const androidachievementimpl: usize = 0x741a488;
    pub const androidappratingpromptprotocol: usize = 0x741a4f0;
    pub const androidappupdate: usize = 0x740b628;
    pub const androidglview: usize = 0x7378d10;
    pub const androidinferredcrashbacktracereport: usize = 0x740b600;
    pub const androidlibloader: usize = 0x7392070;
    pub const androidmarshaller: usize = 0x740b668;
    pub const androidnetworktype: usize = 0x7424100;
    pub const androidscreendensity: usize = 0x7398278;
    pub const androidwidgetdata: usize = 0x741a3b0;
    pub const animatedimage: usize = 0x73a49b0;
    pub const animatingeverythinglog: usize = 0x739f428;
    pub const animationclipprovider: usize = 0x739fcd8;
    pub const animationgraphsa: usize = 0x739fe50;
    pub const animationstreamtracktrace: usize = 0x73a03f0;
    pub const apparchexperimenthelper: usize = 0x7403ae0;
    pub const appbridge: usize = 0x7403be0;
    pub const appconfiguration: usize = 0x73c5700;
    pub const appendonlybuffer: usize = 0x7420698;
    pub const applicationframerate: usize = 0x74206f0;
    pub const applifecyclemanager: usize = 0x740c228;
    pub const appmemusagestatus: usize = 0x7409ae0;
    pub const appplatformqosemergency: usize = 0x740c2b0;
    pub const appshellreporter: usize = 0x73cfc60;
    pub const apptracing: usize = 0x73793e0;
    pub const appupdate: usize = 0x73cc730;
    pub const assetcounter: usize = 0x73e5c00;
    pub const assetdeliveryproxy: usize = 0x7419db8;
    pub const assetpreloading: usize = 0x73d29b0;
    pub const assetprovider: usize = 0x739d688;
    pub const assetqualityservice: usize = 0x73d2108;
    pub const assetreader: usize = 0x7419038;
    pub const assetreaderandroidimpl: usize = 0x7418f58;
    pub const assetreadlogger: usize = 0x7418fe0;
    pub const assetrequesttrace: usize = 0x73c5740;
    pub const assetsavequeue: usize = 0x73fc5a8;
    pub const assetsavequeueprocessorerror: usize = 0x7409c60;
    pub const assetsmanifestmanager: usize = 0x7419158;
    pub const assetsuploadapiflow: usize = 0x73e1788;
    pub const assetupdatenotificationsubscriber: usize = 0x73ecee0;
    pub const asynccodectrace: usize = 0x7394740;
    pub const asynccodectraceverbose: usize = 0x7394750;
    pub const asynchttpqueue: usize = 0x73c5858;
    pub const atomiccachewrite: usize = 0x7419168;
    pub const audio: usize = 0x73797a0;
    pub const audiodeviceinputlog: usize = 0x739d738;
    pub const audioemitter: usize = 0x739c2e0;
    pub const audiofocusmanager: usize = 0x740bd80;
    pub const audiofocusservice: usize = 0x740bd70;
    pub const audioinputprocessortrace: usize = 0x73a5640;
    pub const audiolistener: usize = 0x739c3d8;
    pub const audiospeechtotextlog: usize = 0x739e2b8;
    pub const audiotexttospeech: usize = 0x739cda0;
    pub const audiotrackerworkerthreadtrace: usize = 0x73a1748;
    pub const auroradebuglogs: usize = 0x73d2a80;
    pub const aurorainputlogging: usize = 0x73d2e10;
    pub const aurorainstancediff: usize = 0x73d2e78;
    pub const aurorareplication: usize = 0x7414360;
    pub const aurorarollback: usize = 0x73d2bd8;
    pub const aurorascript: usize = 0x73bbe70;
    pub const aurorascriptapi: usize = 0x73bc428;
    pub const aurorascriptlod: usize = 0x73bbe88;
    pub const aurorascriptrollback: usize = 0x73bbee8;
    pub const aurorascriptservice: usize = 0x73bbef8;
    pub const autoupgradelog: usize = 0x7409e28;
    pub const avatarautosetup: usize = 0x73a2728;
    pub const avatarchangetelemetry: usize = 0x73e3f90;
    pub const avatarchatservicetrace: usize = 0x73a1ec0;
    pub const avatarchatsubsessionanalyticsv3trace: usize = 0x73a1770;
    pub const avatarcreation: usize = 0x73a2738;
    pub const avatareditorserviceitemdetailsbatching: usize = 0x73a3fb0;
    pub const avatarjoinmetrics: usize = 0x74135d8;
    pub const avatarmemorytracker: usize = 0x73dd990;
    pub const avatarsettings: usize = 0x73a22a8;
    pub const backendadsproviderlog: usize = 0x739ac78;
    pub const backpressurethrottling: usize = 0x7382ca0;
    pub const backtracereporter: usize = 0x73e2cf0;
    pub const badgeservice: usize = 0x73d3c68;
    pub const bandwidthtracker: usize = 0x7420798;
    pub const bandwidthtrackerdetail: usize = 0x74207a8;
    pub const baseexperiencecontroller: usize = 0x740a148;
    pub const baseurlprotocol: usize = 0x7410fa8;
    pub const basewraplogchannel: usize = 0x73a2378;
    pub const batchassetapilog: usize = 0x73c8098;
    pub const benchmarkcapture: usize = 0x73b5ea0;
    pub const bootcamp219566log: usize = 0x73d38f8;
    pub const bootcampcli206270log: usize = 0x73d3638;
    pub const bootcampcli206539log: usize = 0x73d34c8;
    pub const bootcampcli206748log: usize = 0x73d34a0;
    pub const bootcampcli207330log: usize = 0x73d3660;
    pub const bootcampcli208683log: usize = 0x73d34f0;
    pub const bootcampcli209433log: usize = 0x73d36f0;
    pub const bootcampcli210481log: usize = 0x73d3718;
    pub const bootcampcli210493log: usize = 0x73d3740;
    pub const bootcampcli210530log: usize = 0x73d37b8;
    pub const bootcampcli210582log: usize = 0x73d3478;
    pub const bootcampcli211073log: usize = 0x73d3428;
    pub const bootcampcli211136log: usize = 0x73d3790;
    pub const bootcampcli211276log: usize = 0x73d37e0;
    pub const bootcampcli211349log: usize = 0x73d3768;
    pub const bootcampcli211424log: usize = 0x73d36a0;
    pub const bootcampcli211426log: usize = 0x73d3808;
    pub const bootcampcli212185log: usize = 0x73d3830;
    pub const bootcampcli212832log: usize = 0x73d3450;
    pub const bootcampcli216820log: usize = 0x73d38a8;
    pub const bootcampcli217287log: usize = 0x73d3858;
    pub const bootcampcli217708log: usize = 0x73d3880;
    pub const bootcampcli218059log: usize = 0x73d38d0;
    pub const bootcampcli219754log: usize = 0x73d3920;
    pub const bootcampcli220390log: usize = 0x73d3948;
    pub const bootcampcli220725log: usize = 0xffffffffffffffff;
    pub const bootcampcli220943log: usize = 0x73d3970;
    pub const bootcampcli222132log: usize = 0x73d3998;
    pub const bootcampcli225432log: usize = 0x73d39c0;
    pub const bootcampcli225882log: usize = 0xffffffffffffffff;
    pub const bootcampcli226199log: usize = 0x73d39e8;
    pub const bootcampcli226375log: usize = 0x73d3a10;
    pub const bootcampcli226477log: usize = 0x73d3a38;
    pub const bootcampcli227655log: usize = 0x73d3a60;
    pub const bootcampcli228759log: usize = 0x73d3a88;
    pub const bootcampcli230301log: usize = 0x73d3ad8;
    pub const bootcampcli230536log: usize = 0x73d3ab0;
    pub const bootcampcli233932log: usize = 0x73d3b00;
    pub const bootcampclidevops9977log: usize = 0x73d36c8;
    pub const browserservicediagnose: usize = 0x73cc748;
    pub const btidutil: usize = 0x7409e68;
    pub const bufferpool: usize = 0x73d9470;
    pub const buildbacktracedata: usize = 0x7420980;
    pub const callanalytics: usize = 0x73d7928;
    pub const calling: usize = 0x740b088;
    pub const callingcore: usize = 0x740b020;
    pub const callinglegclient: usize = 0x740b120;
    pub const callingmanager: usize = 0x740b048;
    pub const calllegstatusesparse: usize = 0x740b110;
    pub const callmanager: usize = 0x73d7900;
    pub const cameratrace: usize = 0x73920f0;
    pub const captureengine: usize = 0x74019a0;
    pub const captureservice: usize = 0x73c0370;
    pub const capturestorage: usize = 0x73e4e68;
    pub const cdec: usize = 0x73a0a60;
    pub const changehistoryperformance: usize = 0x73cc848;
    pub const changemousecommand: usize = 0x73d6798;
    pub const channelloadrecord: usize = 0x73aaae8;
    pub const characterloadtime: usize = 0x73e33e0;
    pub const charactermodeltrackingforjoin: usize = 0x7412180;
    pub const characterrepresentation: usize = 0x73e3f80;
    pub const chatfiltering: usize = 0x73cc9f0;
    pub const clientmemstatus: usize = 0x74199c0;
    pub const clientqos: usize = 0x74199b0;
    pub const clientrecvfromraknet: usize = 0x73b31f8;
    pub const clientruninfo: usize = 0x7403c80;
    pub const clientsettings: usize = 0x73e14f0;
    pub const closedatamodel: usize = 0x73e1340;
    pub const cloudlocalizationtableverbose: usize = 0x73b2ce0;
    pub const clouds: usize = 0x73e1228;
    pub const comcalls: usize = 0x73e10a8;
    pub const commerce: usize = 0x73a6f50;
    pub const composedecal: usize = 0x73d2598;
    pub const configservice: usize = 0x73c5cd8;
    pub const configurewithoutrun: usize = 0x7415da0;
    pub const connectionstatusmonitor: usize = 0x74239d8;
    pub const connectivityprotocolcore: usize = 0x7410970;
    pub const connectivityv2core: usize = 0x74288a8;
    pub const contentproviderrequests: usize = 0x73e1360;
    pub const contentresidency: usize = 0x73db818;
    pub const contextinfomismatch: usize = 0x74205d0;
    pub const cookie: usize = 0x7419100;
    pub const cookiejar: usize = 0x7419118;
    pub const cookieprotocolcore: usize = 0x7410cc0;
    pub const corescripts: usize = 0x73e13d0;
    pub const crash: usize = 0x7424a50;
    pub const crashmetricstorage: usize = 0x7395568;
    pub const crashpadhandlerlog: usize = 0x7419138;
    pub const crashpadinitializationtelemetry: usize = 0x7419148;
    pub const crashreporterinit: usize = 0x73e10d8;
    pub const crashreportlog: usize = 0x7419f70;
    pub const createassetasync: usize = 0x73d23d8;
    pub const creatorconfigassetprovider: usize = 0x73c67a8;
    pub const creatorconfigplatformprovider: usize = 0x73ecd40;
    pub const creatorconfigprovider: usize = 0x73c67d0;
    pub const creatorerror: usize = 0x7379428;
    pub const creatorexperimentationprovider: usize = 0x73c67f8;
    pub const creatoroutput: usize = 0x7379408;
    pub const creatorwarning: usize = 0x7379418;
    pub const crossexperiencecontextualizer: usize = 0x7410a50;
    pub const crossexperienceexecutor: usize = 0x7410a60;
    pub const crossexperiencefactory: usize = 0x7410a40;
    pub const crossexperiencevoicecontroller: usize = 0x7409fe8;
    pub const csg3details: usize = 0x73fbcd8;
    pub const csg3errors: usize = 0x73fbcc8;
    pub const csgerrors: usize = 0x7419cd8;
    pub const csmconnectionmanager: usize = 0x73fbf30;
    pub const cursorcache: usize = 0x73e1c40;
    pub const customappentrypointautojoin: usize = 0x740b950;
    pub const cyclicexecutivethrottling: usize = 0x73a6380;
    pub const cyclicexecutivetiming: usize = 0x73a6390;
    pub const cyclicexecutiveworldsteps: usize = 0x740d178;
    pub const datamodelbindings: usize = 0x7378de8;
    pub const datamodelchangetracking: usize = 0x7399b38;
    pub const datamodeljobs: usize = 0x73a61a8;
    pub const datamodelnotificationjni: usize = 0x7378c30;
    pub const datamodelpatchanalytics: usize = 0x7419178;
    pub const datamodelpatchconfig: usize = 0x7419220;
    pub const datamodelpatchconfigcollection: usize = 0x7419298;
    pub const datamodelpatchconfigurer: usize = 0x7419488;
    pub const datamodelpatcher: usize = 0x7419710;
    pub const datastore: usize = 0x73e4fc0;
    pub const datastorebudget: usize = 0x73e5680;
    pub const debugdurationlogging: usize = 0x73e2958;
    pub const debugenablestreamouttodisklog: usize = 0x7416958;
    pub const debughttptrace: usize = 0x7382a90;
    pub const debuglayoutnode: usize = 0x73c0570;
    pub const debugnetworkbandwidthaudit: usize = 0x7413bb0;
    pub const debugquadtreelogging2: usize = 0x73c0b18;
    pub const debugwebsockettrace: usize = 0x7382dd0;
    pub const deeplinkintentcontext: usize = 0x741a570;
    pub const defaultappratingpromptprotocol: usize = 0x741a4e0;
    pub const defaultmediapickerprotocol: usize = 0x741a0a8;
    pub const deferredassetmanager: usize = 0x740c320;
    pub const deferredrbxmjoin: usize = 0x740b680;
    pub const deferredvoxelupdates: usize = 0x740c6a8;
    pub const designfoundationscore: usize = 0x74288d8;
    pub const designfoundationsservice: usize = 0x7410a30;
    pub const developersubscriptionproductinfo: usize = 0x73a8210;
    pub const devicedisplayhandler: usize = 0x7428910;
    pub const devicelost: usize = 0x73e1168;
    pub const devicerecovery: usize = 0x73989a0;
    pub const digitalsignaturebinary: usize = 0x73fc618;
    pub const disableinvalidateonunbind: usize = 0x73e1318;
    pub const displaywakelock: usize = 0x73ed460;
    pub const displaywakelockguard: usize = 0x7398870;
    pub const distancemetricp1: usize = 0x73e1450;
    pub const dmnotificationmonitor: usize = 0x740b7d8;
    pub const dmrecorderextractor: usize = 0x73ab408;
    pub const domainallowlistchecker: usize = 0x7409f00;
    pub const dragdetectorlog: usize = 0x73b5248;
    pub const dragprofile: usize = 0x73e1138;
    pub const dynamicfastvariablereloader: usize = 0x73c6a20;
    pub const dynamictranslation: usize = 0x73b4da0;
    pub const dynfloodchecker: usize = 0x73cd6e8;
    pub const editableservicelog: usize = 0x73cd488;
    pub const enginecontextdatamodelmismatch: usize = 0x73a64f8;
    pub const error: usize = 0x7424a30;
    pub const errorreporterimpl: usize = 0x741a518;
    pub const eventbroadcast: usize = 0x73c75d0;
    pub const eventstreamimgui: usize = 0x73793a0;
    pub const exampleprotocolcore: usize = 0x7410b38;
    pub const examplev2handler: usize = 0x7410b48;
    pub const experienceactionobservable: usize = 0x740a160;
    pub const experienceauthservice: usize = 0x73cd540;
    pub const experiencecontextholder: usize = 0x7409f60;
    pub const experiencecoordinator: usize = 0x740b690;
    pub const experiencefactory: usize = 0x740b6a0;
    pub const experienceservice: usize = 0x7410ee0;
    pub const experiencestatecapturecontroller: usize = 0x740b548;
    pub const experiencestatecaptureservicetracedebug: usize = 0x73aae68;
    pub const experiencestatecaptureserviceverbosedebug: usize = 0x73aae58;
    pub const experiencestatedeltasverbosedebug: usize = 0x73aadd0;
    pub const experiencestatedeltasverboseerrors: usize = 0x73aadc0;
    pub const experiencestaterecording: usize = 0x73ab228;
    pub const experimentationprotocolcore: usize = 0x7410f68;
    pub const extractpackagedefinition: usize = 0x73cfd78;
    pub const faceanimatortelemetrytrace: usize = 0x73a1708;
    pub const faceanimatorthreadingtrace: usize = 0x73a16f0;
    pub const faceanimatortrace: usize = 0x73a16e0;
    pub const facechatdebugtrace: usize = 0x739efe0;
    pub const facecontrols: usize = 0x73a2368;
    pub const facialageestimationprotocol: usize = 0x741a078;
    pub const facialageestimationservice: usize = 0x73cd630;
    pub const facialanimationstreamingservicev2verbose: usize = 0x73abb70;
    pub const fastclustertrace: usize = 0x73d94b8;
    pub const fastlogvaluechanged: usize = 0x74242a8;
    pub const featurerestrictionmanager: usize = 0x73cd658;
    pub const fileculling: usize = 0x7420848;
    pub const filemeshdatachunkreaderlogchannel: usize = 0x73a25c0;
    pub const filemeshdatavalidatorlogchannel: usize = 0x73a2598;
    pub const filepickercore: usize = 0x74289e8;
    pub const filterandtranslatechatmessage: usize = 0x73ccdd0;
    pub const flagcache: usize = 0x73aabd0;
    pub const fmod: usize = 0x7379cc0;
    pub const fontprovidertimings: usize = 0x741b148;
    pub const fontsubsystem: usize = 0x73c1bb8;
    pub const friendscallingexperiencecontroller: usize = 0x740b6b0;
    pub const friendscallingmodule: usize = 0x7402e10;
    pub const friendservicecache: usize = 0x73cd7e8;
    pub const friendservicecallbacks: usize = 0x73cd808;
    pub const friendservicelocalrequests: usize = 0x73cd818;
    pub const friendservicewebrequests: usize = 0x73cd7f8;
    pub const frm: usize = 0x73e1178;
    pub const fullrenderobjects: usize = 0x73e1298;
    pub const fullwindowmessages: usize = 0x73e10b8;
    pub const gameexplorer: usize = 0x73e10e8;
    pub const gamejoinloadtime: usize = 0x7413300;
    pub const gamejoinutil: usize = 0x740a558;
    pub const gamejoinv2: usize = 0xffffffffffffffff;
    pub const gamepadservice: usize = 0x73e18b8;
    pub const gamepassfreetrial: usize = 0x73a7850;
    pub const gamepassprefetchongamejoin: usize = 0x73a73e0;
    pub const gamepasspurchase: usize = 0x73a7d70;
    pub const gamepassstudioownershipcachefix: usize = 0x73a7420;
    pub const generationservice: usize = 0x73b2750;
    pub const getbundledetailsbatching: usize = 0x73d28b0;
    pub const getlatestassetversionerrors: usize = 0x73d4448;
    pub const getuserspricelevels: usize = 0x73a7728;
    pub const gfxclusters: usize = 0x73e12c8;
    pub const gfxclustersfull: usize = 0x73e12d8;
    pub const glyphprovidercreation: usize = 0x741b128;
    pub const glyphprovidercreationmodernlogversion: usize = 0x741b138;
    pub const glyphrenderer: usize = 0x73d9268;
    pub const gmaeligibiltyresponse: usize = 0x739ad68;
    pub const gongservice: usize = 0x73e0e28;
    pub const googleanalyticstracking: usize = 0x73c8300;
    pub const gpugeometrymanager: usize = 0x73d8bc0;
    pub const graphics: usize = 0x7398b60;
    pub const graphicstexturereductionopengl: usize = 0x7398eb8;
    pub const graphicstexturereductionvulkan: usize = 0x741ae88;
    pub const guiclassusageanalytics: usize = 0x73c0df8;
    pub const guitargetlifetime: usize = 0x73e1148;
    pub const h3connection: usize = 0x7397cc0;
    pub const hangdetection: usize = 0x7424a60;
    pub const hangdetectionjob: usize = 0x74208a8;
    pub const hangmonitor: usize = 0x741a040;
    pub const hardwaremouse: usize = 0x73e1118;
    pub const heartbeatfailure: usize = 0x73d4e00;
    pub const heatmapbackendclient: usize = 0x73e17e8;
    pub const heatmapqueryservice: usize = 0x73e17d0;
    pub const heatmapservice: usize = 0x73e0e68;
    pub const hitchratelog: usize = 0x7395e80;
    pub const hsrlogchannel: usize = 0x73a5aa0;
    pub const httpcache: usize = 0x737e530;
    pub const httpcachetrace: usize = 0x737e540;
    pub const httpclientstatsreportertrace: usize = 0x73c7838;
    pub const httpcookieprotocol: usize = 0x73829c0;
    pub const httpopentelemetrytracing: usize = 0x740e8e0;
    pub const httppointreportertrace: usize = 0x73c7a10;
    pub const httprbxapibudget: usize = 0x73e2268;
    pub const httpretryoverrides: usize = 0x7382be0;
    pub const httpservice: usize = 0x73e2628;
    pub const httpserviceopencloud: usize = 0x73e2618;
    pub const httptrace: usize = 0x737ecf0;
    pub const httptraceerror: usize = 0x737ecb8;
    pub const httptracelight: usize = 0x737ed00;
    pub const httptracenew: usize = 0x737ece0;
    pub const hugehugepersistentlog: usize = 0x7417e58;
    pub const humanoidfloorprocess: usize = 0x73a1620;
    pub const humanoidplatformslog: usize = 0x740cc40;
    pub const idempotentdevproductpurchasing: usize = 0x73a7a70;
    pub const imagecaptureanalytics: usize = 0x73fcaa0;
    pub const immersivebrandedadsclientimpl: usize = 0x739add8;
    pub const immersivebrandedadshttp: usize = 0x739ae50;
    pub const immersivebrandedadsserver: usize = 0x739aec0;
    pub const incomingdatalog: usize = 0x740cc20;
    pub const inexperienceavatarcreation: usize = 0x73a2718;
    pub const inexperiencecreation: usize = 0x73d22c0;
    pub const inferredcrash: usize = 0x7420b70;
    pub const inferredcrashbacktracereportlog: usize = 0x740a678;
    pub const inferredhangtracker: usize = 0x741a058;
    pub const influxdblog: usize = 0x7420450;
    pub const influxtrace: usize = 0x7420460;
    pub const input: usize = 0xffffffffffffffff;
    pub const inputrecorder: usize = 0x73ab320;
    pub const instancepool: usize = 0x739a0c0;
    pub const instancestitchinglog: usize = 0x73d2b80;
    pub const instancetreemanipulation: usize = 0x7398fe8;
    pub const integritycheckedprocessor: usize = 0x73b2db0;
    pub const interactiongroup: usize = 0x739c398;
    pub const internalmessagingservice: usize = 0x73cf388;
    pub const internalmessagingserviceverifier: usize = 0x73ef350;
    pub const isrincomingoutgoingattributes: usize = 0x73dd348;
    pub const isrincomingoutgoingprops: usize = 0x7414f48;
    pub const isrtimestampoffsets: usize = 0x73dd200;
    pub const isteppedlifetime: usize = 0x7424a70;
    pub const ixpcontroller: usize = 0x73ca750;
    pub const ixpflaglinkedexperimentregister: usize = 0x7410f78;
    pub const ixplayers: usize = 0x740a9d8;
    pub const ixpparsingwarning: usize = 0x74242e8;
    pub const ixpservice: usize = 0x73cf350;
    pub const ixpstoragemanager: usize = 0x7409b08;
    pub const jniappbridge: usize = 0x7378c80;
    pub const jninativehelper: usize = 0x7378dd8;
    pub const jnireporting: usize = 0x7378db8;
    pub const joinapiclient: usize = 0x73d4270;
    pub const joindatarxstats: usize = 0x7411670;
    pub const joininstancetypebreakdown: usize = 0x7411698;
    pub const joinsendextraitemcount: usize = 0x73e1440;
    pub const jointimelog: usize = 0x7413648;
    pub const jointinstancelifetime: usize = 0x73e1248;
    pub const jointlifetime: usize = 0x73e1268;
    pub const jsonrpc: usize = 0x73ca828;
    pub const jsonrpcverbose: usize = 0x73ca838;
    pub const keyring: usize = 0x73b4368;
    pub const keyringupdate: usize = 0x73b4378;
    pub const largereplicatortrace: usize = 0x73dd680;
    pub const layeredclothingwrapdeformedbundleid: usize = 0x73a47f8;
    pub const layouterrors: usize = 0x73c2438;
    pub const lbfgs: usize = 0x73a6180;
    pub const legacylock: usize = 0x73e1350;
    pub const libwebrtcimpl: usize = 0x741fb20;
    pub const linkingprotocolcore: usize = 0x741a580;
    pub const lmsclient: usize = 0x73c8388;
    pub const loadsettingszstddictionary: usize = 0x73aaaf8;
    pub const loadtesting: usize = 0x73a6fb0;
    pub const localeidverbose: usize = 0x73b2e20;
    pub const localizationserviceverbose: usize = 0x73b31a8;
    pub const localstorage: usize = 0x7420bb8;
    pub const localstoragehandler: usize = 0x741a088;
    pub const logfilesyncitem: usize = 0x7419de0;
    pub const loggingprotocolcore: usize = 0x7411050;
    pub const logondmsetshuttingdown: usize = 0x73a6630;
    pub const logreporter: usize = 0x73e2c98;
    pub const logsteptimeandnetworkusage: usize = 0x73a63a0;
    pub const loomtrackerenginetrace: usize = 0x73a5690;
    pub const lowmemorywarning: usize = 0x740a920;
    pub const luaappexperiencecontroller: usize = 0x740a700;
    pub const luabridge: usize = 0x73bc4b8;
    pub const luahangedscript: usize = 0x73bda50;
    pub const luamemorypool: usize = 0x73e13e0;
    pub const luaugcfixpoint: usize = 0x73bc4e0;
    pub const luauruntimecodegen: usize = 0x73bc6c8;
    pub const machineiduploader: usize = 0x73e14c0;
    pub const macroprofile: usize = 0x74234d8;
    pub const marketplacepurchasepayload: usize = 0x73a70d8;
    pub const marketplacerecommendationsapi: usize = 0x73a79f8;
    pub const marketplaceshopapi: usize = 0x73a7e80;
    pub const marshalfutureresulttodmthread: usize = 0x739af60;
    pub const matchmakingservice: usize = 0x73f0040;
    pub const maxjoindatasizekb: usize = 0x73e1470;
    pub const mediacodecdriver: usize = 0x7402390;
    pub const megaclusterinit: usize = 0x73e12e8;
    pub const megaclusternetwork: usize = 0x73e12f8;
    pub const megaclusternetworkinit: usize = 0x73e1308;
    pub const megareplicatorconndata: usize = 0x7412158;
    pub const megareplicatorlogdisconnectcleanuplog: usize = 0x7412148;
    pub const memoryheapwalk: usize = 0x74244b0;
    pub const memorylifetime: usize = 0x74243e0;
    pub const memoryprioritization: usize = 0x7420f70;
    pub const memoryreclamationtestv2: usize = 0x7397ff8;
    pub const memorystore: usize = 0x73e57d8;
    pub const memorystoreservice: usize = 0x73cf418;
    pub const meshcompressionlog: usize = 0x73a2600;
    pub const meshloddetails: usize = 0x73a5b88;
    pub const meshsimplificationstats: usize = 0x73a5cb8;
    pub const messagebus: usize = 0x73c55f8;
    pub const messagingservice: usize = 0x73cf578;
    pub const mimalloc: usize = 0x7424958;
    pub const missingdataping: usize = 0x7414028;
    pub const mlpostprocess: usize = 0x73b5400;
    pub const mlservice: usize = 0x73b5390;
    pub const modelbundletrace: usize = 0x73b52e8;
    pub const modelcompleteclient: usize = 0x7412080;
    pub const modelcompleteserver: usize = 0x7412070;
    pub const modeldeliverytrace: usize = 0x73b5278;
    pub const modellod: usize = 0x73dcf58;
    pub const modelloddetailed: usize = 0x73d9b48;
    pub const modelskinningtransformsview: usize = 0x73d4968;
    pub const modeltranscoder: usize = 0x73fc3f0;
    pub const moderationservice: usize = 0x73cf6b8;
    pub const momentsservice: usize = 0x73c1560;
    pub const mousecommand: usize = 0x73e1370;
    pub const mousecommandlifetime: usize = 0x73e1158;
    pub const multifilterwarning: usize = 0x74242c8;
    pub const mutexlifetime: usize = 0x7424a80;
    pub const nativeadscore: usize = 0x741a0b8;
    pub const nativeallocationprofiler: usize = 0x74241a8;
    pub const nativedm: usize = 0x7378e28;
    pub const nativeengine: usize = 0x7378e80;
    pub const nativeinput: usize = 0x7378ea8;
    pub const nativemain: usize = 0x7378eb8;
    pub const nativestartpage: usize = 0x73e10f8;
    pub const navigation: usize = 0x73b5d98;
    pub const navigationdetail: usize = 0x73b5ab8;
    pub const navigationhang: usize = 0x73b5a18;
    pub const ncnnbackendtrace: usize = 0x73b53c0;
    pub const network: usize = 0x73b4048;
    pub const networkaudit: usize = 0x737ed20;
    pub const networkbandwidthmanagertrace: usize = 0x7412800;
    pub const networkcache: usize = 0x73e1400;
    pub const networkclient: usize = 0x7411428;
    pub const networkcluster: usize = 0x7414fe8;
    pub const networkdataassertdata: usize = 0x73cd3f8;
    pub const networkdetailed: usize = 0x73b3c20;
    pub const networkemulationudpsocket: usize = 0x7396930;
    pub const networkemulationupdater: usize = 0x7412d58;
    pub const networkinstances: usize = 0x73e1420;
    pub const networkitemqueuedtor: usize = 0x7411ff0;
    pub const networkixp: usize = 0x73b3268;
    pub const networkjdiimpact: usize = 0x74142d8;
    pub const networkjoin: usize = 0x73e1480;
    pub const networkjoindetails: usize = 0x73e1490;
    pub const networkownershiperrors: usize = 0x73fa6b0;
    pub const networkpacketsreceive: usize = 0x7413be0;
    pub const networkpauselogging: usize = 0x73e3990;
    pub const networkprofilerchannel: usize = 0x73b4550;
    pub const networkreaditem: usize = 0x73e1430;
    pub const networksenderstalltracking: usize = 0x7413858;
    pub const networkserver: usize = 0x74157d8;
    pub const networksharedqueue: usize = 0x7412600;
    pub const networksharedqueuecleanup: usize = 0x7412090;
    pub const networksocketreceiveerror: usize = 0x73b3c40;
    pub const networksocketsenderror: usize = 0x73b3c30;
    pub const networkstatsreport: usize = 0x7414f20;
    pub const networkstepsmultipliers: usize = 0x7415070;
    pub const networkstreaming: usize = 0x7416d80;
    pub const networkstreamingexpandedshapequery: usize = 0x7417788;
    pub const networksyncmemoryusage: usize = 0x74122c0;
    pub const networktrace: usize = 0x73b3a20;
    pub const newnetworkphysicslog: usize = 0x740cc30;
    pub const notificationlogs: usize = 0x73c10a0;
    pub const notificationservice: usize = 0x73cfc70;
    pub const npcquery: usize = 0x73b5350;
    pub const opaquecontentupload: usize = 0x7409c38;
    pub const opencloudservice: usize = 0x73f0830;
    pub const output: usize = 0x7424a20;
    pub const package: usize = 0x73e3140;
    pub const packagelink: usize = 0x73e2f20;
    pub const packagemanager: usize = 0x73e3250;
    pub const packageutilities: usize = 0x73c7ec8;
    pub const pagemilestoneregistry: usize = 0x73aba10;
    pub const parameterizehandler: usize = 0x73b4878;
    pub const partinstancelifetime: usize = 0x73e1238;
    pub const partstreamingrequests: usize = 0x74118d0;
    pub const pathfindingdetail: usize = 0x73b5e38;
    pub const pathfindingperf: usize = 0x73b5e48;
    pub const paymentsprotocol: usize = 0x741a968;
    pub const paymentsprotocolimpl: usize = 0x741a998;
    pub const paymentsprotocolinternal: usize = 0x741a978;
    pub const paymentsprotocolutil: usize = 0x741a988;
    pub const paymentsprotocolv2: usize = 0x741a9e8;
    pub const paymentsprotocolv2impl: usize = 0x741a9c0;
    pub const peermonotonicclock: usize = 0x73d6bb8;
    pub const percentilereportstats: usize = 0x74231f0;
    pub const percentilereportverbose: usize = 0x7423200;
    pub const performancecontroldisplayrefreshrate: usize = 0x7378f20;
    pub const performancecontrolharmonycomputecoordinator: usize = 0x7395a68;
    pub const performancecontrolixp: usize = 0x740aba8;
    pub const performancecontrolmemorybudget: usize = 0x7395d68;
    pub const performancecontrolservice: usize = 0x740c0a0;
    pub const performancecontrolthermalthrottle: usize = 0x7395330;
    pub const performancecontrolutil: usize = 0x740ab08;
    pub const performancetelemetry: usize = 0x73be2e0;
    pub const permissions: usize = 0x739e890;
    pub const photo2avatar: usize = 0x73a29b8;
    pub const physicalconfigdatamigration: usize = 0x73faf00;
    pub const physics: usize = 0x73a0bb0;
    pub const physicsimprovedcyclicexecutivethrottledata: usize = 0x740d298;
    pub const physicsmeshcompression: usize = 0x73a0b18;
    pub const physicsnetwork: usize = 0x7413020;
    pub const physicsstepspersecond: usize = 0x73d4e10;
    pub const pinshortcutcore: usize = 0x741a1b8;
    pub const pinshortcutservice: usize = 0x7410a70;
    pub const pioneerconfig: usize = 0x7379440;
    pub const placeassetidsservice: usize = 0x73e0f08;
    pub const player: usize = 0x73e13f0;
    pub const playercharacterloadinglog: usize = 0x73e4110;
    pub const playerconfigurer: usize = 0x7413580;
    pub const playerdata: usize = 0x73c7f28;
    pub const playerdevicetrust: usize = 0x73e40e0;
    pub const playerfeedbackpromptlog: usize = 0x73d5560;
    pub const playergui: usize = 0x73c1650;
    pub const playerhydrationservice: usize = 0x73e0fc0;
    pub const playerlocaleidverbose: usize = 0x73e3aa8;
    pub const playerscripts: usize = 0x73e4a60;
    pub const playershutdownluatimeoutseconds: usize = 0x73e1500;
    pub const playerviewservicetrace: usize = 0x73e8110;
    pub const pluginactivation: usize = 0x73be1a0;
    pub const pluginloadingenhanced: usize = 0x73be190;
    pub const plugintesting: usize = 0x73be1b0;
    pub const policyservice: usize = 0x73b4888;
    pub const poplatencyservice: usize = 0x73b6060;
    pub const postuploader: usize = 0x73c24e0;
    pub const powertracemodule: usize = 0x7419e68;
    pub const powertracesessionobserver: usize = 0x740b988;
    pub const ppjprogresshalt: usize = 0x74137e8;
    pub const prefetchprotocol: usize = 0x73e28a0;
    pub const preloaded: usize = 0x73fbe08;
    pub const preloadedcachemanager: usize = 0x73fbec8;
    pub const preloadedcacheverifier: usize = 0x73fbed8;
    pub const preloadedrbxmserializer: usize = 0x73fbef0;
    pub const preloadlinkedscriptstiming: usize = 0x73bc598;
    pub const presetchatmanager: usize = 0x73be458;
    pub const primalobjective: usize = 0xffffffffffffffff;
    pub const primitivelifetime: usize = 0x73e1258;
    pub const primitivemidphaseextentsmap: usize = 0x740c4b0;
    pub const productinfobatching: usize = 0x73a7628;
    pub const profiletelemetry: usize = 0x7423728;
    pub const propertyset: usize = 0x73c8238;
    pub const pushpixels: usize = 0x73e11f8;
    pub const qml: usize = 0x73e1108;
    pub const queueservice: usize = 0x73f2438;
    pub const r15character: usize = 0x73fa640;
    pub const raknetconnecttrace: usize = 0x73b3220;
    pub const raknetdeferredqueue: usize = 0x73b3248;
    pub const raknetjoinordisconnectrequest: usize = 0x73b3258;
    pub const raknetmissingpingpong: usize = 0x73b39b8;
    pub const raknetpkttrace: usize = 0x73b3a30;
    pub const raknetstoppedproduction: usize = 0x73b3870;
    pub const rbxassert: usize = 0x7424980;
    pub const rbxfiberspanprocessor: usize = 0x740e918;
    pub const rbxmegaclusterinit: usize = 0x73e12b8;
    pub const rbxmegaclustersupdate: usize = 0x73e12a8;
    pub const rbxmfilemanager: usize = 0x7419800;
    pub const rbxnntensortrace: usize = 0x73b53d0;
    pub const rbxotlphttpexporter: usize = 0x740e958;
    pub const rbxstorage: usize = 0x737f2d0;
    pub const rbxtelemetrybatch: usize = 0x738a9c0;
    pub const rbxtransportchanneltracker: usize = 0x7397bc8;
    pub const rbxtransportclientlog: usize = 0x7418510;
    pub const rbxtransportconnectionmigration: usize = 0x7396420;
    pub const rbxtransportcontrolnetstreams: usize = 0x7397b70;
    pub const rbxtransportdummyclient: usize = 0x7418340;
    pub const rbxtransportdummyserver: usize = 0x7418470;
    pub const rbxtransportendpointaddr: usize = 0x7396270;
    pub const rbxtransporthttph3listener: usize = 0x7397e70;
    pub const rbxtransportintegration: usize = 0x73dd0b8;
    pub const rbxtransportiolibcontext: usize = 0x7396850;
    pub const rbxtransportngtcp2: usize = 0x7396410;
    pub const rbxtransportquicconnection: usize = 0x7396400;
    pub const rbxtransportquicpacker: usize = 0x7396968;
    pub const rbxtransportquicpacketsender: usize = 0x7397450;
    pub const rbxtransportquicserversocket: usize = 0x7396780;
    pub const rbxtransportquicsocket: usize = 0x7396a20;
    pub const rbxtransportrbxtransportserver: usize = 0x7418628;
    pub const rbxtransportrecvthreadoverload: usize = 0x7397478;
    pub const rbxtransportrnaconnectionmigration: usize = 0x7397c80;
    pub const rbxtransportrnaexp: usize = 0x7395fd0;
    pub const rbxtransportrnaexpapplistener: usize = 0x7397ec8;
    pub const rbxtransportrnaexpconnection: usize = 0x7397850;
    pub const rbxtransportrnaexplistener: usize = 0x7396028;
    pub const rbxtransportrnaexpslot: usize = 0x7397e08;
    pub const rbxtransportrnaprefixprocessor: usize = 0x7396218;
    pub const rbxtransportstunpopprobe: usize = 0x73b60b0;
    pub const rbxtransportsyspoller: usize = 0x73968b0;
    pub const rbxtransportsyssocket: usize = 0x7396908;
    pub const rbxtransporttimepointtracker: usize = 0x7397b00;
    pub const rbxtransporttls: usize = 0x73967d8;
    pub const rccloadinternalmoduleinfo: usize = 0x73bd070;
    pub const rccnetlatency: usize = 0x7418d60;
    pub const rccrealtimerelay: usize = 0x73fbfa8;
    pub const rccsoundlength: usize = 0x739cd90;
    pub const realtimecorenotification: usize = 0x73fc0c8;
    pub const realtimemedia: usize = 0x73fcc30;
    pub const realtimemediatelemetry: usize = 0x73fce08;
    pub const realtimeprotocol: usize = 0x741a9f8;
    pub const realtimereliabilitymeasurement: usize = 0x73fc1c8;
    pub const recommendationsystem: usize = 0x74184e0;
    pub const reconcilechataccess: usize = 0x73cca00;
    pub const reducemeshdebuglog: usize = 0x73a6158;
    pub const registerbacktracereportercallback: usize = 0x740a608;
    pub const reliabilitylayerlog: usize = 0x73b3d10;
    pub const remoteanimationstreamsourcetrace: usize = 0x73a03e0;
    pub const remotedebuggerserver: usize = 0x73bc9c0;
    pub const renderadvskygroup: usize = 0x73da100;
    pub const renderbreakdown: usize = 0x73e1278;
    pub const renderbreakdowndetails: usize = 0x73e1288;
    pub const renderdoc: usize = 0x73da048;
    pub const renderenvmappbr: usize = 0x73d8ef8;
    pub const renderfastcluster: usize = 0x73d8b00;
    pub const renderinstancedcluster2: usize = 0x73d8d38;
    pub const renderinstanceglob: usize = 0x73d92f0;
    pub const renderlightgrid: usize = 0x73dc8e0;
    pub const renderlightgridageproportion: usize = 0x73dc8f0;
    pub const rendermeshmanager: usize = 0x73d9920;
    pub const renderpipeline: usize = 0x73dccd0;
    pub const renderstatsonlogs: usize = 0x73e1208;
    pub const rendertest: usize = 0x73da008;
    pub const rendertexturecompositor: usize = 0x73db730;
    pub const rendertexturecompositorbudget: usize = 0x73db740;
    pub const replicationdatacachelifetime: usize = 0x7412060;
    pub const replicationdatacaching: usize = 0x73e14a0;
    pub const replicationdatalifetime: usize = 0x73e1410;
    pub const replicationjoinbatchlog: usize = 0x74121f0;
    pub const replicatorclosestatstrace: usize = 0x7414b08;
    pub const replicatorpropertycoalescing: usize = 0x7413bd0;
    pub const reportfeonstartup: usize = 0x74157c8;
    pub const requestwrapper: usize = 0x740abe8;
    pub const resetfilters: usize = 0x74242b8;
    pub const responsiveunit: usize = 0x73c1218;
    pub const rewardedvideo: usize = 0x739a938;
    pub const rm3tier0configrefreshlogs: usize = 0x73b6a00;
    pub const rm3tier0visualfiltermonitoringlogs: usize = 0x73b67c8;
    pub const robloxinputgesture: usize = 0x740ac28;
    pub const robloxluaota: usize = 0x73c5730;
    pub const robloxtelemetry: usize = 0x7386970;
    pub const robloxtelemetryfactory: usize = 0x7423950;
    pub const robloxwndinit: usize = 0x73e10c8;
    pub const robuxtransfereligibility: usize = 0x73a7e58;
    pub const robuxtransfers: usize = 0x73a70c8;
    pub const rolloutwarning: usize = 0x74242f8;
    pub const romarkscreenshot: usize = 0x74235f8;
    pub const rtanimationtrackertrace: usize = 0x73a5630;
    pub const rtciodefaultinterface: usize = 0x7397e60;
    pub const rtmessagingtrace: usize = 0x73a16a8;
    pub const runtimecontentlog: usize = 0x73d5348;
    pub const runtimeinjector: usize = 0x7409be0;
    pub const rupp: usize = 0x73b33b0;
    pub const rupptokenclientlog2: usize = 0x7396328;
    pub const rupptokenlog: usize = 0x73963c8;
    pub const rvcaptureexternal: usize = 0x73920b0;
    pub const rvideobufferpool: usize = 0x7394b98;
    pub const rvideomemlogging: usize = 0x7392190;
    pub const rvideotrace: usize = 0x7392170;
    pub const rvideowarning: usize = 0x7392180;
    pub const safeareainsetchanges: usize = 0x73c0f88;
    pub const safety: usize = 0x73e14d0;
    pub const safetylogs: usize = 0x73b6b48;
    pub const scopedconnection: usize = 0x7424b28;
    pub const screenprotocolcore: usize = 0x73c5658;
    pub const screentime: usize = 0x740adc8;
    pub const scriptcontext: usize = 0x73e13a0;
    pub const scriptcontextadd: usize = 0x73e1380;
    pub const scriptcontextclose: usize = 0x73e13b0;
    pub const scriptcontextremove: usize = 0x73e1390;
    pub const scriptprint: usize = 0x73e14e0;
    pub const serialization: usize = 0x73d4b48;
    pub const serializationtrace: usize = 0x73b52f8;
    pub const serializer: usize = 0x73fc808;
    pub const serveadresponsedebug: usize = 0x739b030;
    pub const serverauthorityperplayerinputlogging: usize = 0x73bdd10;
    pub const serverruppgenerator: usize = 0x73963f0;
    pub const sessionauthobserver: usize = 0x73bf890;
    pub const sessioncrypto: usize = 0x73b39c8;
    pub const sessionidlecontroller: usize = 0x73bf868;
    pub const sessionl2validationhelper: usize = 0x73bf900;
    pub const sessionservice: usize = 0x73bf7e0;
    pub const sessionsubscribereventlog: usize = 0x73bf8d0;
    pub const sessionsystrayobserver: usize = 0x73bf910;
    pub const sessiontransitionfsm: usize = 0x7423b38;
    pub const shapefit: usize = 0x73a5b18;
    pub const sharedstringcacheinfo: usize = 0x74162f0;
    pub const sharedstringmmapbytecodecopies: usize = 0x73fc738;
    pub const sharelinkhandler: usize = 0x741a7c8;
    pub const shipsinnightgarbagecollection: usize = 0x7411528;
    pub const signalrcore: usize = 0x73fc230;
    pub const signalrcoreerror: usize = 0x73fc240;
    pub const signalrcorenetworkhandler: usize = 0x73fc220;
    pub const signalsubservicelogs: usize = 0x73e4a50;
    pub const simsolversnapshottelemetrytrace: usize = 0x740e4e8;
    pub const singlesurfaceapp: usize = 0x740b708;
    pub const skinmorph: usize = 0x73a5b60;
    pub const skinningsubsets: usize = 0x73a24e0;
    pub const slimloader: usize = 0x73cad20;
    pub const slimpropertysetlog: usize = 0x73d3f20;
    pub const slimrenderer: usize = 0x73cad00;
    pub const slimrendereranimation: usize = 0x73dac80;
    pub const slimreplicationlog: usize = 0x73cad10;
    pub const slimservicelog: usize = 0x73cacf0;
    pub const slowhttprequest: usize = 0x73c5868;
    pub const socialampfeatureevaluationmanager: usize = 0x73be940;
    pub const socialcounterpartymanager: usize = 0x73be758;
    pub const socialservice: usize = 0x73d53e8;
    pub const sound: usize = 0x7379ce0;
    pub const soundcheckresult: usize = 0x73798d8;
    pub const soundtrace: usize = 0x7379cd0;
    pub const spatialfiltersanity: usize = 0x740cf20;
    pub const speechtotext: usize = 0x73d08f8;
    pub const speechtotextservicelog: usize = 0x739cd80;
    pub const sqlite: usize = 0x737f618;
    pub const ssao: usize = 0x73e11e8;
    pub const sseclient: usize = 0x73c6280;
    pub const stagedrolloutparsingwarning: usize = 0x74242d8;
    pub const startupcontroller: usize = 0x740af70;
    pub const stats: usize = 0x73d0a90;
    pub const stratussession: usize = 0x73fd380;
    pub const stratussessionhistory: usize = 0x7401558;
    pub const stratuswebview: usize = 0x741a250;
    pub const streamingobserverdetailed: usize = 0x7417b80;
    pub const streamingobserverprimitivedetailed: usize = 0x7417ba8;
    pub const streamingpinlog: usize = 0x7416600;
    pub const streamjoblimits: usize = 0x7416e80;
    pub const streammrf: usize = 0x74176a0;
    pub const streamprefetch: usize = 0x7416bc0;
    pub const studiopackages: usize = 0x73c7eb8;
    pub const studioperformancemeasurements: usize = 0x7379110;
    pub const studiotasks: usize = 0x7398680;
    pub const styling: usize = 0x741af90;
    pub const stylingpropertiespanel: usize = 0x741b0e0;
    pub const subscriptiondataparsing: usize = 0x73a80c0;
    pub const subscriptionmembership: usize = 0x73a77f8;
    pub const subscriptionpurchase: usize = 0x73a80a0;
    pub const subscriptionpurchasecallback: usize = 0x73a80b0;
    pub const surfacecontroller: usize = 0x740b998;
    pub const surfacecontrollerdebug: usize = 0x740b9a8;
    pub const systemdialoghandler: usize = 0x741a208;
    pub const systemthemeservice: usize = 0x741a228;
    pub const taskschedulerinit: usize = 0x7424a90;
    pub const taskschedulerrun: usize = 0x7424aa0;
    pub const tdigest: usize = 0x7423fc8;
    pub const teamcreateautosave: usize = 0x740e658;
    pub const teamcreateserverscriptchanges: usize = 0x7413bc0;
    pub const teamcreateusersave: usize = 0x73e4830;
    pub const teamtest: usize = 0x74158c0;
    pub const telemetrybatchmanager: usize = 0x738a9d0;
    pub const telemetryprotocol: usize = 0x741aa38;
    pub const telemetryreliabilitycounters: usize = 0x738ab80;
    pub const telemetryservice: usize = 0x7410c80;
    pub const telemetryseveritysetting: usize = 0xffffffffffffffff;
    pub const telemetrystorage: usize = 0x738ab90;
    pub const teleport: usize = 0x73d5ad8;
    pub const teleporthistorybuttonslog: usize = 0x73d5c50;
    pub const terraincelllistener: usize = 0x73d47a8;
    pub const testcaseassertions: usize = 0x73d5dd8;
    pub const testserviceconnectionmanager: usize = 0x73d5d78;
    pub const testservicelog: usize = 0x73d5cc0;
    pub const text: usize = 0x741b2e8;
    pub const textchannelwindow: usize = 0x73beb20;
    pub const textchatfiltering: usize = 0x73beb10;
    pub const textchatmessagepolicy: usize = 0x73bf950;
    pub const textchatsummary: usize = 0x73be398;
    pub const textracelog: usize = 0x73db828;
    pub const textsafetyanalyticssender: usize = 0x73b4db8;
    pub const textscraper: usize = 0x73b4a98;
    pub const texttospeech: usize = 0x73d0c28;
    pub const texturecageprojection: usize = 0x73a4840;
    pub const texturemanager2: usize = 0x73dbd60;
    pub const texturemanager2priority: usize = 0x73dbd08;
    pub const texturemanager2reducemipswatch: usize = 0x73db848;
    pub const texturemanager2residency: usize = 0x73db838;
    pub const texturepackgenerator: usize = 0x73cffc8;
    pub const texturepackpropsetuploader: usize = 0x73d07a8;
    pub const thermalmanager: usize = 0x73d86a8;
    pub const thirdpartyuserservice: usize = 0x73e4a28;
    pub const thumbnailplayercharacterloadinglog: usize = 0x73e4120;
    pub const thumbnailrender: usize = 0x73e11c8;
    pub const thumbnailvideostreamtrace: usize = 0x739b070;
    pub const tombstonecache: usize = 0x73aad68;
    pub const tool: usize = 0x73d0d20;
    pub const touchinputservicegesture: usize = 0x73e1d00;
    pub const tracedebuglog: usize = 0x73dd950;
    pub const trackeranimationstreamsourcetrace: usize = 0x73a03b8;
    pub const trackerlodcontrollertrace: usize = 0x73a17c8;
    pub const trackerstreamanimationtrace: usize = 0x73a0360;
    pub const trackhttprequest: usize = 0x737ed10;
    pub const trackpublishinghashoutput: usize = 0x73a6440;
    pub const transcoder: usize = 0x73d00e8;
    pub const transformidentityfaillog: usize = 0x73a0b28;
    pub const transitiontype: usize = 0x740a338;
    pub const translationlocaleidverbose: usize = 0x73b4b40;
    pub const transportparamsparser: usize = 0x74182f8;
    pub const ttmetricp1: usize = 0x73e1460;
    pub const turnapiclient: usize = 0x73b6088;
    pub const txbwstatlog: usize = 0x73b3d20;
    pub const ugcexperiencecontroller: usize = 0x740b400;
    pub const uibackdropeffectslog: usize = 0x73dda48;
    pub const uidragdetectorlog: usize = 0x73c0b90;
    pub const uiocclusionmetrics: usize = 0x73c1418;
    pub const uirendertextureflow: usize = 0x73dc1a0;
    pub const unexpectedserviceinstancecountslog: usize = 0xffffffffffffffff;
    pub const universechatchannelmonitorlog: usize = 0x73bf960;
    pub const universechatmessagemanager: usize = 0x73be4b0;
    pub const unreliableitems: usize = 0x7415668;
    pub const updatecontroller: usize = 0x74190f0;
    pub const us14116: usize = 0x73e14b0;
    pub const usercontroller: usize = 0x740b558;
    pub const userinputprofile: usize = 0x73e1128;
    pub const vcs: usize = 0x73e3008;
    pub const verbs: usize = 0x73e1098;
    pub const versionhistory: usize = 0x73d1388;
    pub const video: usize = 0x73ddc98;
    pub const videoadaption: usize = 0x7394c10;
    pub const videoanalytics: usize = 0x73ddcf0;
    pub const videobasetrace: usize = 0x7401e70;
    pub const videocache: usize = 0x7399e30;
    pub const videocapture: usize = 0x73e1088;
    pub const videocodec: usize = 0x7394730;
    pub const videodeviceinputtrace: usize = 0x7401aa0;
    pub const videofeaturecontroltrace: usize = 0x7401b28;
    pub const videoframe: usize = 0x73e5888;
    pub const videoframetrace: usize = 0x73e5878;
    pub const videoinputprocessortrace: usize = 0x73a5650;
    pub const videomanager: usize = 0x73dc438;
    pub const videomemorypool: usize = 0x7394720;
    pub const videometrics: usize = 0x74015f8;
    pub const videoplaybackmanagertrace: usize = 0x7401b40;
    pub const videoplayer: usize = 0x7401c88;
    pub const videoplaylistselector: usize = 0x7394d10;
    pub const videoreaddatadebugspew: usize = 0x7402028;
    pub const videoscreencaptureservice: usize = 0x7401dd0;
    pub const videoselftest: usize = 0x74019b8;
    pub const videoserver: usize = 0x73d1580;
    pub const videoservice: usize = 0x73e5b08;
    pub const videoserviceclient: usize = 0x7401e60;
    pub const videostream: usize = 0x7402008;
    pub const videothumbnailgeneratortrace: usize = 0x7402430;
    pub const videotrace: usize = 0x7402018;
    pub const videovp9hardwaredecoder: usize = 0x7402038;
    pub const viewrbxbase: usize = 0x73e11a8;
    pub const viewrbxinit: usize = 0x73e11b8;
    pub const vipteleport: usize = 0x73d5b30;
    pub const visualengineinit: usize = 0x73e1218;
    pub const voicechatcontrolplanetracinglogs: usize = 0x73bfbc8;
    pub const voicechaterror: usize = 0x741edf0;
    pub const voicechatlogs: usize = 0x73bfbb8;
    pub const voicechatrequesttrace: usize = 0x741ede0;
    pub const voxel: usize = 0x74025f0;
    pub const voxelgridstreaming: usize = 0x7418f10;
    pub const voxelizer: usize = 0x7402cf8;
    pub const vr: usize = 0x7398990;
    pub const vrhaptics: usize = 0x73d9c08;
    pub const vrservice: usize = 0x73d1120;
    pub const waitforall: usize = 0x73a2b68;
    pub const warning: usize = 0x7424a40;
    pub const weakthreadref: usize = 0x73e13c0;
    pub const webchatfiltering: usize = 0x73cc9e0;
    pub const weblogincontroller: usize = 0x7410fd8;
    pub const webloginprotocol: usize = 0x7410fb8;
    pub const webrtcinput: usize = 0x7398620;
    pub const websocketclient: usize = 0x73e2840;
    pub const websockettrace: usize = 0x7382de0;
    pub const websockettraceerror: usize = 0x7382dc0;
    pub const websockettracelight: usize = 0x7382df0;
    pub const webstreamclient: usize = 0x73e2888;
    pub const webview: usize = 0x741a290;
    pub const webviewconfiglogs: usize = 0x741a280;
    pub const widgetdata: usize = 0x741a318;
    pub const wildmeshsimplifierlog: usize = 0x73a5d10;
    pub const windowprotocolcore: usize = 0x73c24f0;
    pub const windowprotocolservice: usize = 0x7410c40;
    pub const withdatamodelcontext: usize = 0x73d62d8;
    pub const worldstepsbehind: usize = 0x740d218;
    pub const worldstepsbehindg: usize = 0x740d228;
    pub const wrapcontentprovidercache: usize = 0x73a4238;
    pub const wraplogchannel: usize = 0x73a4720;
    pub const writeonlybuffer: usize = 0x7424d38;
    pub const writerequestingthreadlog: usize = 0x73a6568;
    pub const wrr: usize = 0x73dcca8;
}
pub mod feature {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const faceid: usize = 0x98;
    pub const inout: usize = 0x9c;
    pub const leftright: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const topbottom: usize = 0xa4;
}
pub mod featurematchingservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod featurematchingsession {
}
pub mod featurematchingtable {
    pub const archivable: usize = 0x94;
    pub const data: usize = 0xb8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const schemaname: usize = 0xa0;
}
pub mod featurerestrictionmanager {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod featuresearchparams {
    pub const anchorcostscale: usize = 0x68;
    pub const anchorignorestagfilters: usize = 0x80;
    pub const anchorrow: usize = 0x6c;
    pub const maxdistance: usize = 0x70;
    pub const maxresults: usize = 0x74;
    pub const normalizationkey: usize = 0x58;
    pub const returnchannelcosts: usize = 0x81;
    pub const selectionmode: usize = 0x78;
    pub const selectionseed: usize = 0x60;
    pub const selectiontemperature: usize = 0x7c;
}
pub mod filemanagerservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod filemesh {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const meshcontent: usize = 0xd0;
    pub const meshid: usize = 0xd0;
    pub const name: usize = 0x68;
    pub const offset: usize = 0xa0;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const scale: usize = 0xac;
    pub const texturecontent: usize = 0xf8;
    pub const textureid: usize = 0xf8;
    pub const vertexcolor: usize = 0xb8;
}
pub mod filepickerservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod fire {
    pub const archivable: usize = 0x94;
    pub const color: usize = 0xa0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xc8;
    pub const heat: usize = 0xc0;
    pub const heat_xml: usize = 0xc0;
    pub const localtransparencymodifier: usize = 0xb8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const secondarycolor: usize = 0xac;
    pub const size: usize = 0xc4;
    pub const size_xml: usize = 0xc4;
    pub const timescale: usize = 0xbc;
}
pub mod flag {
    pub const archivable: usize = 0x94;
    pub const canbedropped: usize = 0x440;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x441;
    pub const grip: usize = 0x410;
    pub const gripforward: usize = 0x418;
    pub const grippos: usize = 0x434;
    pub const gripright: usize = 0x410;
    pub const gripup: usize = 0x414;
    pub const levelofdetail: usize = 0x134;
    pub const lodentity: usize = 0xa8;
    pub const manualactivationonly: usize = 0x442;
    pub const modelmeshcframe: usize = 0xf8;
    pub const modelmeshdata: usize = 0xd8;
    pub const modelmeshsize: usize = 0x128;
    pub const modelstreamingmode: usize = 0x138;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const primarypart: usize = 0xb8;
    pub const requireshandle: usize = 0x443;
    pub const sandboxed: usize = 0x94;
    pub const scale: usize = 0x13c;
    pub const scalefactor: usize = 0x13c;
    pub const slimanimationtarget: usize = 0xc8;
    pub const slimhash: usize = 0xe0;
    pub const slimnormalizationdata: usize = 0xe8;
    pub const teamcolor: usize = 0x540;
    pub const texturecontent: usize = 0x308;
    pub const textureid: usize = 0x308;
    pub const tooltip: usize = 0x3f8;
    pub const worldpivotdata: usize = 0xf0;
}
pub mod flagstand {
    pub const archivable: usize = 0x94;
    pub const audiocancollide: usize = 0x117;
    pub const backparama: usize = 0xa8;
    pub const backparamb: usize = 0xac;
    pub const backsurface: usize = 0xb0;
    pub const backsurfaceinput: usize = 0xb4;
    pub const bottomparama: usize = 0xb8;
    pub const bottomparamb: usize = 0xbc;
    pub const bottomsurface: usize = 0xc0;
    pub const bottomsurfaceinput: usize = 0xc4;
    pub const brickcolor: usize = 0x114;
    pub const castshadow: usize = 0x118;
    pub const color: usize = 0x114;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const formfactor: usize = 0x1a8;
    pub const formfactorraw: usize = 0x1a8;
    pub const frontparama: usize = 0xc8;
    pub const frontparamb: usize = 0xcc;
    pub const frontsurface: usize = 0xd0;
    pub const frontsurfaceinput: usize = 0xd4;
    pub const leftparama: usize = 0xd8;
    pub const leftparamb: usize = 0xdc;
    pub const leftsurface: usize = 0xe0;
    pub const leftsurfaceinput: usize = 0xe4;
    pub const localtransparencymodifier: usize = 0xe8;
    pub const locked: usize = 0x119;
    pub const massless: usize = 0x11a;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const reflectance: usize = 0xec;
    pub const rightparama: usize = 0xf0;
    pub const rightparamb: usize = 0xf4;
    pub const rightsurface: usize = 0xf8;
    pub const rightsurfaceinput: usize = 0xfc;
    pub const sandboxed: usize = 0x94;
    pub const shape: usize = 0x1a9;
    pub const teamcolor: usize = 0x1ac;
    pub const topparama: usize = 0x100;
    pub const topparamb: usize = 0x104;
    pub const topsurface: usize = 0x108;
    pub const topsurfaceinput: usize = 0x10c;
    pub const transparency: usize = 0x110;
}
pub mod flagstandservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod flangesoundeffect {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const depth: usize = 0xe0;
    pub const enabled: usize = 0xa4;
    pub const mix: usize = 0xe4;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const priority: usize = 0xa0;
    pub const rate: usize = 0xe8;
    pub const sandboxed: usize = 0x94;
}
pub mod floatcurve {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod floorwire {
    pub const archivable: usize = 0x94;
    pub const color: usize = 0xc0;
    pub const color3: usize = 0xc0;
    pub const cycleoffset: usize = 0x128;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const from: usize = 0x100;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const studsbetweentextures: usize = 0x12c;
    pub const texture: usize = 0xe8;
    pub const texturesize: usize = 0x120;
    pub const to: usize = 0x110;
    pub const transparency: usize = 0xcc;
    pub const velocity: usize = 0x130;
    pub const visible: usize = 0xd0;
    pub const wireradius: usize = 0x134;
}
pub mod fluidforcesensor {
    pub const archivable: usize = 0x94;
    pub const buoyancyforce: usize = 0x248;
    pub const buoyancytorque: usize = 0x254;
    pub const centerofpressure: usize = 0x260;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const force: usize = 0x26c;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const torque: usize = 0x278;
    pub const updatetype: usize = 0x98;
}
pub mod flyweightservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod folder {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const icontint: usize = 0xa8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod followrotationbonebehavior {
    pub const archivable: usize = 0x94;
    pub const counterrotate: usize = 0xac;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const driver: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const weight: usize = 0xa8;
}
pub mod followtwistbonebehavior {
    pub const archivable: usize = 0x94;
    pub const axis: usize = 0xc8;
    pub const axismode: usize = 0xcc;
    pub const counterrotate: usize = 0xd4;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const driver: usize = 0x98;
    pub const endbone: usize = 0xa8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const startbone: usize = 0xb8;
    pub const weight: usize = 0xd0;
}
pub mod forcefield {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const visible: usize = 0xa0;
}
pub mod formfactorpart {
    pub const archivable: usize = 0x94;
    pub const audiocancollide: usize = 0x117;
    pub const backparama: usize = 0xa8;
    pub const backparamb: usize = 0xac;
    pub const backsurface: usize = 0xb0;
    pub const backsurfaceinput: usize = 0xb4;
    pub const bottomparama: usize = 0xb8;
    pub const bottomparamb: usize = 0xbc;
    pub const bottomsurface: usize = 0xc0;
    pub const bottomsurfaceinput: usize = 0xc4;
    pub const brickcolor: usize = 0x114;
    pub const castshadow: usize = 0x118;
    pub const color: usize = 0x114;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const formfactor: usize = 0x1a8;
    pub const formfactorraw: usize = 0x1a8;
    pub const frontparama: usize = 0xc8;
    pub const frontparamb: usize = 0xcc;
    pub const frontsurface: usize = 0xd0;
    pub const frontsurfaceinput: usize = 0xd4;
    pub const leftparama: usize = 0xd8;
    pub const leftparamb: usize = 0xdc;
    pub const leftsurface: usize = 0xe0;
    pub const leftsurfaceinput: usize = 0xe4;
    pub const localtransparencymodifier: usize = 0xe8;
    pub const locked: usize = 0x119;
    pub const massless: usize = 0x11a;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const reflectance: usize = 0xec;
    pub const rightparama: usize = 0xf0;
    pub const rightparamb: usize = 0xf4;
    pub const rightsurface: usize = 0xf8;
    pub const rightsurfaceinput: usize = 0xfc;
    pub const sandboxed: usize = 0x94;
    pub const topparama: usize = 0x100;
    pub const topparamb: usize = 0x104;
    pub const topsurface: usize = 0x108;
    pub const topsurfaceinput: usize = 0x10c;
    pub const transparency: usize = 0x110;
}
pub mod frame {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const active: usize = 0x340;
    pub const anchorpoint: usize = 0x2f0;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const automaticsize: usize = 0x2f8;
    pub const backgroundcolor3: usize = 0x2d8;
    pub const backgroundtransparency: usize = 0x2fc;
    pub const bordercolor: usize = 0x2e4;
    pub const bordercolor3: usize = 0x2e4;
    pub const bordermode: usize = 0x300;
    pub const bordersizepixel: usize = 0x304;
    pub const clipsdescendants: usize = 0x341;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const dragbeginconnectioncount: usize = 0x308;
    pub const draggable: usize = 0x342;
    pub const dragstoppedconnectioncount: usize = 0x30c;
    pub const guistate: usize = 0x310;
    pub const inputsink: usize = 0x334;
    pub const interactable: usize = 0x343;
    pub const isnotoccluded: usize = 0x11d;
    pub const layoutorder: usize = 0x314;
    pub const mouseenterconnectioncount: usize = 0x318;
    pub const mouseleaveconnectioncount: usize = 0x31c;
    pub const mousemovedconnectioncount: usize = 0x320;
    pub const mousewheelbackwardconnectioncount: usize = 0x324;
    pub const mousewheelforwardconnectioncount: usize = 0x328;
    pub const name: usize = 0x68;
    pub const nextselectiondown: usize = 0x258;
    pub const nextselectionleft: usize = 0x268;
    pub const nextselectionright: usize = 0x278;
    pub const nextselectionup: usize = 0x288;
    pub const parent: usize = 0x60;
    pub const position: usize = 0x2a8;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const rotation: usize = 0x32c;
    pub const sandboxed: usize = 0x94;
    pub const selectable: usize = 0x344;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const selectionimageobject: usize = 0x298;
    pub const selectionorder: usize = 0x330;
    pub const selectionrect2d: usize = 0x2b8;
    pub const sink: usize = 0x334;
    pub const size: usize = 0x2c8;
    pub const sizeconstraint: usize = 0x338;
    pub const style: usize = 0x668;
    pub const totalgroupscale: usize = 0x118;
    pub const visible: usize = 0x345;
    pub const zindex: usize = 0x33c;
}
pub mod friendpages {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isfinished: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod friendscallinginstance {
    pub const archivable: usize = 0x94;
    pub const callid: usize = 0x98;
    pub const conversationid: usize = 0xb0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const endreason: usize = 0xd0;
    pub const initiatoruserid: usize = 0xc8;
    pub const isdeafened: usize = 0xdc;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const phase: usize = 0xd4;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const volume: usize = 0xd8;
}
pub mod friendscallingparticipant {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const error: usize = 0xa0;
    pub const islocalmuted: usize = 0xb0;
    pub const isspeaking: usize = 0xb1;
    pub const leavereason: usize = 0xa4;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const status: usize = 0xa8;
    pub const userid: usize = 0x98;
    pub const volume: usize = 0xac;
}
pub mod friendscallingservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod friendservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod functionaltest {
    pub const allowsleep: usize = 0xb8;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const description: usize = 0x98;
    pub const hasmigratedsettingstotestservice: usize = 0xb9;
    pub const is30fpsthrottleenabled: usize = 0xba;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const physicsenvironmentalthrottle: usize = 0xbb;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const timeout: usize = 0xb0;
}
pub mod functiondescriptor {
    pub const function: usize = 0xa8;
}
pub mod functions {
    pub const findpartonray: usize = 0x5dafd66;
    pub const findpartonraywithignorelist: usize = 0x5db0078;
    pub const findpartonraywithwhitelist: usize = 0x5db012a;
    pub const print: usize = 0x46b614c;
    pub const raycast: usize = 0x5db4e70;
    pub const shapecast: usize = 0x5db692e;
}
pub mod gamedownloaderservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod gamepadservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const gamepadcursorenabled: usize = 0xb0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod gamepassservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod gamesettings {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod generatedfolder {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const icontint: usize = 0xa8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod generationservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod genericchallengeservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod genericsettings {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod geometry {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod geometryservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod gettextboundsparams {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const font: usize = 0xb8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const richtext: usize = 0xc8;
    pub const sandboxed: usize = 0x94;
    pub const size: usize = 0xc0;
    pub const text: usize = 0xa0;
    pub const width: usize = 0xc4;
}
pub mod globaldatastore {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod globals {
    pub const visual_engine: usize = 0x7a77a38;
}
pub mod globalsettings {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod glue {
    pub const active: usize = 0x130;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa0;
    pub const f0: usize = 0x170;
    pub const f1: usize = 0x17c;
    pub const f2: usize = 0x188;
    pub const f3: usize = 0x194;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod gongservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod groundcontroller {
    pub const accelerationlean: usize = 0xc0;
    pub const accelerationtime: usize = 0xc4;
    pub const active: usize = 0xa4;
    pub const archivable: usize = 0x94;
    pub const balancemaxtorque: usize = 0xc8;
    pub const balancerigidityenabled: usize = 0xa5;
    pub const balancespeed: usize = 0xcc;
    pub const datacost: usize = 0xb0;
    pub const decelerationtime: usize = 0xd0;
    pub const definescapabilities: usize = 0x94;
    pub const friction: usize = 0xd4;
    pub const frictionweight: usize = 0xd8;
    pub const groundoffset: usize = 0xdc;
    pub const movespeedfactor: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const standforce: usize = 0xe0;
    pub const standspeed: usize = 0xe4;
    pub const turnspeedfactor: usize = 0xe8;
}
pub mod groupservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod guibase {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod guibase2d {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isnotoccluded: usize = 0x11d;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const sandboxed: usize = 0x94;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const totalgroupscale: usize = 0x118;
}
pub mod guibase3d {
    pub const archivable: usize = 0x94;
    pub const color: usize = 0xc0;
    pub const color3: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const transparency: usize = 0xcc;
    pub const visible: usize = 0xd0;
}
pub mod guibutton {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const active: usize = 0x340;
    pub const anchorpoint: usize = 0x2f0;
    pub const archivable: usize = 0x94;
    pub const autobuttoncolor: usize = 0x6ac;
    pub const autolocalize: usize = 0x11c;
    pub const automaticsize: usize = 0x2f8;
    pub const backgroundcolor3: usize = 0x2d8;
    pub const backgroundtransparency: usize = 0x2fc;
    pub const bordercolor: usize = 0x2e4;
    pub const bordercolor3: usize = 0x2e4;
    pub const bordermode: usize = 0x300;
    pub const bordersizepixel: usize = 0x304;
    pub const clipsdescendants: usize = 0x341;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const dragbeginconnectioncount: usize = 0x308;
    pub const draggable: usize = 0x342;
    pub const dragstoppedconnectioncount: usize = 0x30c;
    pub const guistate: usize = 0x310;
    pub const hoverhapticeffect: usize = 0x668;
    pub const inputsink: usize = 0x334;
    pub const interactable: usize = 0x343;
    pub const isnotoccluded: usize = 0x11d;
    pub const layoutorder: usize = 0x314;
    pub const modal: usize = 0x6ad;
    pub const mousebutton1clickconnectioncount: usize = 0x690;
    pub const mousebutton1downconnectioncount: usize = 0x694;
    pub const mousebutton1upconnectioncount: usize = 0x698;
    pub const mousebutton2clickconnectioncount: usize = 0x69c;
    pub const mousebutton2downconnectioncount: usize = 0x6a0;
    pub const mousebutton2upconnectioncount: usize = 0x6a4;
    pub const mouseenterconnectioncount: usize = 0x318;
    pub const mouseleaveconnectioncount: usize = 0x31c;
    pub const mousemovedconnectioncount: usize = 0x320;
    pub const mousewheelbackwardconnectioncount: usize = 0x324;
    pub const mousewheelforwardconnectioncount: usize = 0x328;
    pub const name: usize = 0x68;
    pub const nextselectiondown: usize = 0x258;
    pub const nextselectionleft: usize = 0x268;
    pub const nextselectionright: usize = 0x278;
    pub const nextselectionup: usize = 0x288;
    pub const parent: usize = 0x60;
    pub const position: usize = 0x2a8;
    pub const predictionmode: usize = 0x97;
    pub const presshapticeffect: usize = 0x678;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const rotation: usize = 0x32c;
    pub const sandboxed: usize = 0x94;
    pub const selectable: usize = 0x344;
    pub const selected: usize = 0x6ae;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const selectionimageobject: usize = 0x298;
    pub const selectionorder: usize = 0x330;
    pub const selectionrect2d: usize = 0x2b8;
    pub const sink: usize = 0x334;
    pub const size: usize = 0x2c8;
    pub const sizeconstraint: usize = 0x338;
    pub const style: usize = 0x6a8;
    pub const totalgroupscale: usize = 0x118;
    pub const visible: usize = 0x345;
    pub const zindex: usize = 0x33c;
}
pub mod guidregistryservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod guilabel {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const active: usize = 0x340;
    pub const anchorpoint: usize = 0x2f0;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const automaticsize: usize = 0x2f8;
    pub const backgroundcolor3: usize = 0x2d8;
    pub const backgroundtransparency: usize = 0x2fc;
    pub const bordercolor: usize = 0x2e4;
    pub const bordercolor3: usize = 0x2e4;
    pub const bordermode: usize = 0x300;
    pub const bordersizepixel: usize = 0x304;
    pub const clipsdescendants: usize = 0x341;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const dragbeginconnectioncount: usize = 0x308;
    pub const draggable: usize = 0x342;
    pub const dragstoppedconnectioncount: usize = 0x30c;
    pub const guistate: usize = 0x310;
    pub const inputsink: usize = 0x334;
    pub const interactable: usize = 0x343;
    pub const isnotoccluded: usize = 0x11d;
    pub const layoutorder: usize = 0x314;
    pub const mouseenterconnectioncount: usize = 0x318;
    pub const mouseleaveconnectioncount: usize = 0x31c;
    pub const mousemovedconnectioncount: usize = 0x320;
    pub const mousewheelbackwardconnectioncount: usize = 0x324;
    pub const mousewheelforwardconnectioncount: usize = 0x328;
    pub const name: usize = 0x68;
    pub const nextselectiondown: usize = 0x258;
    pub const nextselectionleft: usize = 0x268;
    pub const nextselectionright: usize = 0x278;
    pub const nextselectionup: usize = 0x288;
    pub const parent: usize = 0x60;
    pub const position: usize = 0x2a8;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const rotation: usize = 0x32c;
    pub const sandboxed: usize = 0x94;
    pub const selectable: usize = 0x344;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const selectionimageobject: usize = 0x298;
    pub const selectionorder: usize = 0x330;
    pub const selectionrect2d: usize = 0x2b8;
    pub const sink: usize = 0x334;
    pub const size: usize = 0x2c8;
    pub const sizeconstraint: usize = 0x338;
    pub const totalgroupscale: usize = 0x118;
    pub const visible: usize = 0x345;
    pub const zindex: usize = 0x33c;
}
pub mod guimain {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const cliptodevicesafearea: usize = 0x494;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const displayorder: usize = 0x488;
    pub const enabled: usize = 0x260;
    pub const ignoreguiinset: usize = 0x490;
    pub const ignorestitlebarreservation: usize = 0x495;
    pub const inputsinkenabled: usize = 0x258;
    pub const isnotoccluded: usize = 0x11d;
    pub const name: usize = 0x68;
    pub const ontopofcoreblur: usize = 0x496;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const resetonspawn: usize = 0x261;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const safeareacompatibility: usize = 0x48c;
    pub const sandboxed: usize = 0x94;
    pub const screeninsets: usize = 0x490;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const tabkeyboardnavigation: usize = 0x262;
    pub const totalgroupscale: usize = 0x118;
    pub const zindexbehavior: usize = 0x25c;
}
pub mod guiobject {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const active: usize = 0x340;
    pub const anchorpoint: usize = 0x2f0;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const automaticsize: usize = 0x2f8;
    pub const automaticsizefallback: usize = 0x2f8;
    pub const backgroundcolor3: usize = 0x2d8;
    pub const backgroundtransparency: usize = 0x2fc;
    pub const bordercolor: usize = 0x2e4;
    pub const bordercolor3: usize = 0x2e4;
    pub const bordermode: usize = 0x300;
    pub const bordersizepixel: usize = 0x304;
    pub const clipsdescendants: usize = 0x341;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const dragbeginconnectioncount: usize = 0x308;
    pub const draggable: usize = 0x342;
    pub const dragstoppedconnectioncount: usize = 0x30c;
    pub const guistate: usize = 0x310;
    pub const inputsink: usize = 0x334;
    pub const interactable: usize = 0x343;
    pub const isnotoccluded: usize = 0x11d;
    pub const layoutorder: usize = 0x314;
    pub const mouseenterconnectioncount: usize = 0x318;
    pub const mouseleaveconnectioncount: usize = 0x31c;
    pub const mousemovedconnectioncount: usize = 0x320;
    pub const mousewheelbackwardconnectioncount: usize = 0x324;
    pub const mousewheelforwardconnectioncount: usize = 0x328;
    pub const name: usize = 0x68;
    pub const nextselectiondown: usize = 0x258;
    pub const nextselectionleft: usize = 0x268;
    pub const nextselectionright: usize = 0x278;
    pub const nextselectionup: usize = 0x288;
    pub const parent: usize = 0x60;
    pub const position: usize = 0x2a8;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const rotation: usize = 0x32c;
    pub const sandboxed: usize = 0x94;
    pub const selectable: usize = 0x344;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const selectionimageobject: usize = 0x298;
    pub const selectionorder: usize = 0x330;
    pub const selectionrect2d: usize = 0x2b8;
    pub const sink: usize = 0x334;
    pub const size: usize = 0x2c8;
    pub const sizeconstraint: usize = 0x338;
    pub const totalgroupscale: usize = 0x118;
    pub const visible: usize = 0x345;
    pub const zindex: usize = 0x33c;
}
pub mod guiservice {
    pub const archivable: usize = 0x94;
    pub const coreeffectfolder: usize = 0xb0;
    pub const coreguifolder: usize = 0xc0;
    pub const coreguinavigationenabled: usize = 0x408;
    pub const coreuisafeareainsetbottomright: usize = 0x100;
    pub const coreuisafeareainsettopleft: usize = 0x108;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const displayscalingmode: usize = 0x128;
    pub const fullscreenviewport: usize = 0xd0;
    pub const guinavigationenabled: usize = 0x134;
    pub const hardwaresafeareainsetbottomright: usize = 0x110;
    pub const hardwaresafeareainsettopleft: usize = 0x118;
    pub const menuisopen: usize = 0x135;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const screencontextrawscreenscale: usize = 0x12c;
    pub const screencontexttopbarinset: usize = 0xe0;
    pub const selectedcoreobject: usize = 0x558;
    pub const topbarinset: usize = 0xf0;
    pub const touchcontrolsenabled: usize = 0x136;
    pub const viewportdisplaysize: usize = 0x130;
    pub const viewportsizeinmm: usize = 0x120;
}
pub mod handleadornment {
    pub const adorncullingmode: usize = 0x13c;
    pub const adornee: usize = 0xd8;
    pub const alwaysontop: usize = 0x144;
    pub const archivable: usize = 0x94;
    pub const cframe: usize = 0x100;
    pub const color: usize = 0xc0;
    pub const color3: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const gizmoreference: usize = 0xf0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const sizerelativeoffset: usize = 0x130;
    pub const transparency: usize = 0xcc;
    pub const visible: usize = 0xd0;
    pub const zindex: usize = 0x140;
}
pub mod handles {
    pub const adornee: usize = 0xd8;
    pub const archivable: usize = 0x94;
    pub const color: usize = 0xc0;
    pub const color3: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const faces: usize = 0x104;
    pub const mousebutton1downconnectioncount: usize = 0x108;
    pub const mousebutton1upconnectioncount: usize = 0x10c;
    pub const mousedragconnectioncount: usize = 0x110;
    pub const mouseenterconnectioncount: usize = 0x114;
    pub const mouseleaveconnectioncount: usize = 0x118;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const style: usize = 0x11c;
    pub const transparency: usize = 0xcc;
    pub const visible: usize = 0xd0;
}
pub mod handlesbase {
    pub const adornee: usize = 0xd8;
    pub const archivable: usize = 0x94;
    pub const color: usize = 0xc0;
    pub const color3: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const transparency: usize = 0xcc;
    pub const visible: usize = 0xd0;
}
pub mod hapticeffect {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const looped: usize = 0xcc;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const position: usize = 0xb8;
    pub const predictionmode: usize = 0x97;
    pub const radius: usize = 0xc4;
    pub const sandboxed: usize = 0x94;
    pub const r#type: usize = 0xc8;
    pub const waveformdata: usize = 0xa0;
}
pub mod hapticservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod harmonyservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod hat {
    pub const archivable: usize = 0x94;
    pub const attachmentforward: usize = 0xa8;
    pub const attachmentpoint: usize = 0xa0;
    pub const attachmentpos: usize = 0xc4;
    pub const attachmentright: usize = 0xa0;
    pub const attachmentup: usize = 0xa4;
    pub const backendaccoutrementstate: usize = 0xd0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod heapprofilerservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod heatmapqueryservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod heatmapservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod heightmapimporterservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod hiddenplayerservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const localhiddenplayer: usize = 0xa8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod hiddensurfaceremovalasset {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const hsrmeshiddata: usize = 0xb0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod highlight {
    pub const adornee: usize = 0xa0;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const depthmode: usize = 0xc8;
    pub const enabled: usize = 0xdc;
    pub const fillcolor: usize = 0xb0;
    pub const filltransparency: usize = 0xcc;
    pub const linethickness: usize = 0xd0;
    pub const name: usize = 0x68;
    pub const outlinecolor: usize = 0xbc;
    pub const outlinetransparency: usize = 0xd4;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const reservedid: usize = 0xd8;
    pub const sandboxed: usize = 0x94;
}
pub mod hingeconstraint {
    pub const actuatortype: usize = 0x158;
    pub const angularresponsiveness: usize = 0x15c;
    pub const angularspeed: usize = 0x160;
    pub const angularvelocity: usize = 0x164;
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0xf8;
    pub const attachment1: usize = 0x118;
    pub const color: usize = 0xd8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa1;
    pub const limitsenabled: usize = 0x188;
    pub const lowerangle: usize = 0x168;
    pub const motormaxacceleration: usize = 0x16c;
    pub const motormaxtorque: usize = 0x170;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const radius: usize = 0x174;
    pub const restitution: usize = 0x178;
    pub const sandboxed: usize = 0x94;
    pub const servomaxtorque: usize = 0x17c;
    pub const softlockservouponreachingtarget: usize = 0x189;
    pub const targetangle: usize = 0x180;
    pub const upperangle: usize = 0x184;
    pub const visible: usize = 0xdc;
}
pub mod hint {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const text: usize = 0xa0;
}
pub mod hole {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const faceid: usize = 0x98;
    pub const inout: usize = 0x9c;
    pub const leftright: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const topbottom: usize = 0xa4;
}
pub mod hopper {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod hopperbin {
    pub const active: usize = 0x3fc;
    pub const archivable: usize = 0x94;
    pub const bintype: usize = 0x3f8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const levelofdetail: usize = 0x134;
    pub const lodentity: usize = 0xa8;
    pub const modelmeshcframe: usize = 0xf8;
    pub const modelmeshdata: usize = 0xd8;
    pub const modelmeshsize: usize = 0x128;
    pub const modelstreamingmode: usize = 0x138;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const primarypart: usize = 0xb8;
    pub const sandboxed: usize = 0x94;
    pub const scale: usize = 0x13c;
    pub const scalefactor: usize = 0x13c;
    pub const slimanimationtarget: usize = 0xc8;
    pub const slimhash: usize = 0xe0;
    pub const slimnormalizationdata: usize = 0xe8;
    pub const texturecontent: usize = 0x308;
    pub const textureid: usize = 0x308;
    pub const worldpivotdata: usize = 0xf0;
}
pub mod hsrdatacontentprovider {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod httprbxapiservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod httprequest {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod httpservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const httpenabled: usize = 0xa1;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod humanoid {
    pub const archivable: usize = 0x94;
    pub const autojumpenabled: usize = 0x1bc;
    pub const automaticscalingenabled: usize = 0x1be;
    pub const autorotate: usize = 0x1bd;
    pub const bodypartscollidableondeath: usize = 0x1bf;
    pub const breakjointsondeath: usize = 0x1c0;
    pub const cameramaxdistance: usize = 0x154;
    pub const cameramindistance: usize = 0x158;
    pub const cameramode: usize = 0x15c;
    pub const cameraoffset: usize = 0x100;
    pub const collisiontype: usize = 0x160;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const displaydistancetype: usize = 0x164;
    pub const displayname: usize = 0xa0;
    pub const evaluatestatemachine: usize = 0x1c1;
    pub const finishedstate: usize = 0x1c2;
    pub const floormaterial: usize = 0x108;
    pub const health: usize = 0x174;
    pub const health_xml: usize = 0x174;
    pub const healthdisplaydistance: usize = 0x16c;
    pub const healthdisplaytype: usize = 0x170;
    pub const hipheight: usize = 0x178;
    pub const humanoidrootpart: usize = 0x5a0;
    pub const internalanimationhipheight: usize = 0x17c;
    pub const internalavatarrulesrootpartsize: usize = 0x10c;
    pub const internalavatarrulesrootpartsizescaleswithbody: usize = 0x1c3;
    pub const internalbodyscale: usize = 0x118;
    pub const internaldisplayname: usize = 0xb8;
    pub const internalheadscale: usize = 0x180;
    pub const internaloriginalhipheight: usize = 0x184;
    pub const jump: usize = 0x1c4;
    pub const jumpheight: usize = 0x188;
    pub const jumppower: usize = 0x18c;
    pub const jumpreplicate: usize = 0x1c4;
    pub const leftleg: usize = 0x490;
    pub const leftlegr15: usize = 0x500;
    pub const maxhealth: usize = 0x190;
    pub const maxslopeangle: usize = 0x194;
    pub const movedirection: usize = 0x124;
    pub const movedirectioninternal: usize = 0x124;
    pub const name: usize = 0x68;
    pub const namedisplaydistance: usize = 0x198;
    pub const nameocclusion: usize = 0x19c;
    pub const networkhumanoidstate: usize = 0x1a0;
    pub const nofloortimerstate: usize = 0x1a4;
    pub const overridedefaultcollisions: usize = 0x1ca;
    pub const parent: usize = 0x60;
    pub const platformstand: usize = 0x1c5;
    pub const predictionmode: usize = 0x97;
    pub const requiresneck: usize = 0x1c6;
    pub const rightleg: usize = 0x480;
    pub const rightlegr15: usize = 0x530;
    pub const rigtype: usize = 0x1a8;
    pub const rootpart: usize = 0x5a0;
    pub const rotationtype: usize = 0x1ac;
    pub const sandboxed: usize = 0x94;
    pub const seatpart: usize = 0xe0;
    pub const sit: usize = 0x1c7;
    pub const strafe: usize = 0x1c8;
    pub const targetpoint: usize = 0x130;
    pub const timerstate: usize = 0x1b0;
    pub const torso: usize = 0x5a0;
    pub const usejumppower: usize = 0x1c9;
    pub const usesavatarcollider: usize = 0x1ca;
    pub const walkangleerror: usize = 0x1b4;
    pub const walkdirection: usize = 0x13c;
    pub const walkspeed: usize = 0x1b8;
    pub const walktopart: usize = 0xf0;
    pub const walktopoint: usize = 0x148;
}
pub mod humanoidcontroller {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod humanoiddescription {
    pub const accessoryblob: usize = 0x160;
    pub const archivable: usize = 0x94;
    pub const bodytypescale: usize = 0x130;
    pub const climbanimation: usize = 0xd0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const depthscale: usize = 0x134;
    pub const face: usize = 0xd8;
    pub const fallanimation: usize = 0xe0;
    pub const graphictshirt: usize = 0xe8;
    pub const headscale: usize = 0x138;
    pub const heightscale: usize = 0x13c;
    pub const idleanimation: usize = 0xf0;
    pub const jumpanimation: usize = 0xf8;
    pub const moodanimation: usize = 0x100;
    pub const name: usize = 0x68;
    pub const numberemotesloaded: usize = 0x140;
    pub const pants: usize = 0x108;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const proportionscale: usize = 0x144;
    pub const resetincludesbodyparts: usize = 0x14c;
    pub const runanimation: usize = 0x110;
    pub const sandboxed: usize = 0x94;
    pub const shirt: usize = 0x118;
    pub const staticfacialanimation: usize = 0x14d;
    pub const swimanimation: usize = 0x120;
    pub const useavatarsettings: usize = 0x14e;
    pub const walkanimation: usize = 0x128;
    pub const widthscale: usize = 0x148;
}
pub mod humanoidrigdescription {
    pub const archivable: usize = 0x94;
    pub const chest: usize = 0x98;
    pub const chestrangemax: usize = 0x648;
    pub const chestrangemin: usize = 0x654;
    pub const chestsize: usize = 0x858;
    pub const chesttposeadjustment: usize = 0x1f8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const headbase: usize = 0xa8;
    pub const headbaserangemax: usize = 0x660;
    pub const headbaserangemin: usize = 0x66c;
    pub const headbasesize: usize = 0x85c;
    pub const headbasetposeadjustment: usize = 0x228;
    pub const leftankle: usize = 0xb8;
    pub const leftanklerangemax: usize = 0x678;
    pub const leftanklerangemin: usize = 0x684;
    pub const leftanklesize: usize = 0x860;
    pub const leftankletposeadjustment: usize = 0x258;
    pub const leftclavicle: usize = 0xc8;
    pub const leftclaviclerangemax: usize = 0x690;
    pub const leftclaviclerangemin: usize = 0x69c;
    pub const leftclaviclesize: usize = 0x864;
    pub const leftclavicletposeadjustment: usize = 0x288;
    pub const leftelbow: usize = 0xd8;
    pub const leftelbowrangemax: usize = 0x6a8;
    pub const leftelbowrangemin: usize = 0x6b4;
    pub const leftelbowsize: usize = 0x868;
    pub const leftelbowtposeadjustment: usize = 0x2b8;
    pub const lefthip: usize = 0xe8;
    pub const lefthiprangemax: usize = 0x6c0;
    pub const lefthiprangemin: usize = 0x6cc;
    pub const lefthipsize: usize = 0x86c;
    pub const lefthiptposeadjustment: usize = 0x2e8;
    pub const leftknee: usize = 0xf8;
    pub const leftkneerangemax: usize = 0x6d8;
    pub const leftkneerangemin: usize = 0x6e4;
    pub const leftkneesize: usize = 0x870;
    pub const leftkneetposeadjustment: usize = 0x318;
    pub const leftshoulder: usize = 0x108;
    pub const leftshoulderrangemax: usize = 0x6f0;
    pub const leftshoulderrangemin: usize = 0x6fc;
    pub const leftshouldersize: usize = 0x874;
    pub const leftshouldertposeadjustment: usize = 0x348;
    pub const lefttoebase: usize = 0x118;
    pub const lefttoebaserangemax: usize = 0x708;
    pub const lefttoebaserangemin: usize = 0x714;
    pub const lefttoebasesize: usize = 0x878;
    pub const lefttoebasetposeadjustment: usize = 0x378;
    pub const leftwrist: usize = 0x128;
    pub const leftwristrangemax: usize = 0x720;
    pub const leftwristrangemin: usize = 0x72c;
    pub const leftwristsize: usize = 0x87c;
    pub const leftwristtposeadjustment: usize = 0x3a8;
    pub const name: usize = 0x68;
    pub const neck: usize = 0x138;
    pub const neckrangemax: usize = 0x738;
    pub const neckrangemin: usize = 0x744;
    pub const necksize: usize = 0x880;
    pub const necktposeadjustment: usize = 0x3d8;
    pub const originoffset: usize = 0x408;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const rightankle: usize = 0x148;
    pub const rightanklerangemax: usize = 0x750;
    pub const rightanklerangemin: usize = 0x75c;
    pub const rightanklesize: usize = 0x884;
    pub const rightankletposeadjustment: usize = 0x438;
    pub const rightclavicle: usize = 0x158;
    pub const rightclaviclerangemax: usize = 0x768;
    pub const rightclaviclerangemin: usize = 0x774;
    pub const rightclaviclesize: usize = 0x888;
    pub const rightclavicletposeadjustment: usize = 0x468;
    pub const rightelbow: usize = 0x168;
    pub const rightelbowrangemax: usize = 0x780;
    pub const rightelbowrangemin: usize = 0x78c;
    pub const rightelbowsize: usize = 0x88c;
    pub const rightelbowtposeadjustment: usize = 0x498;
    pub const righthip: usize = 0x178;
    pub const righthiprangemax: usize = 0x798;
    pub const righthiprangemin: usize = 0x7a4;
    pub const righthipsize: usize = 0x890;
    pub const righthiptposeadjustment: usize = 0x4c8;
    pub const rightknee: usize = 0x188;
    pub const rightkneerangemax: usize = 0x7b0;
    pub const rightkneerangemin: usize = 0x7bc;
    pub const rightkneesize: usize = 0x894;
    pub const rightkneetposeadjustment: usize = 0x4f8;
    pub const rightshoulder: usize = 0x198;
    pub const rightshoulderrangemax: usize = 0x7c8;
    pub const rightshoulderrangemin: usize = 0x7d4;
    pub const rightshouldersize: usize = 0x898;
    pub const rightshouldertposeadjustment: usize = 0x528;
    pub const righttoebase: usize = 0x1a8;
    pub const righttoebaserangemax: usize = 0x7e0;
    pub const righttoebaserangemin: usize = 0x7ec;
    pub const righttoebasesize: usize = 0x89c;
    pub const righttoebasetposeadjustment: usize = 0x558;
    pub const rightwrist: usize = 0x1b8;
    pub const rightwristrangemax: usize = 0x7f8;
    pub const rightwristrangemin: usize = 0x804;
    pub const rightwristsize: usize = 0x8a0;
    pub const rightwristtposeadjustment: usize = 0x588;
    pub const root: usize = 0x1c8;
    pub const rootrangemax: usize = 0x810;
    pub const rootrangemin: usize = 0x81c;
    pub const rootsize: usize = 0x8a4;
    pub const roottposeadjustment: usize = 0x5b8;
    pub const sandboxed: usize = 0x94;
    pub const spine: usize = 0x1d8;
    pub const spinerangemax: usize = 0x828;
    pub const spinerangemin: usize = 0x834;
    pub const spinesize: usize = 0x8a8;
    pub const spinetposeadjustment: usize = 0x5e8;
    pub const waist: usize = 0x1e8;
    pub const waistrangemax: usize = 0x840;
    pub const waistrangemin: usize = 0x84c;
    pub const waistsize: usize = 0x8ac;
    pub const waisttposeadjustment: usize = 0x618;
}
pub mod ikcontrol {
    pub const archivable: usize = 0x94;
    pub const chainroot: usize = 0xa0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x150;
    pub const endeffector: usize = 0xb0;
    pub const endeffectoroffset: usize = 0xe0;
    pub const name: usize = 0x68;
    pub const offset: usize = 0x110;
    pub const parent: usize = 0x60;
    pub const pole: usize = 0xc0;
    pub const predictionmode: usize = 0x97;
    pub const priority: usize = 0x140;
    pub const sandboxed: usize = 0x94;
    pub const smoothtime: usize = 0x144;
    pub const target: usize = 0xd0;
    pub const r#type: usize = 0x148;
    pub const weight: usize = 0x14c;
}
pub mod ilegacystudiobridge {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod imagebutton {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const active: usize = 0x340;
    pub const anchorpoint: usize = 0x2f0;
    pub const archivable: usize = 0x94;
    pub const autobuttoncolor: usize = 0x6ac;
    pub const autolocalize: usize = 0x11c;
    pub const automaticsize: usize = 0x2f8;
    pub const backgroundcolor3: usize = 0x2d8;
    pub const backgroundtransparency: usize = 0x2fc;
    pub const bordercolor: usize = 0x2e4;
    pub const bordercolor3: usize = 0x2e4;
    pub const bordermode: usize = 0x300;
    pub const bordersizepixel: usize = 0x304;
    pub const clipsdescendants: usize = 0x341;
    pub const contentimagesize: usize = 0xa64;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const dragbeginconnectioncount: usize = 0x308;
    pub const draggable: usize = 0x342;
    pub const dragstoppedconnectioncount: usize = 0x30c;
    pub const guistate: usize = 0x310;
    pub const hoverhapticeffect: usize = 0x668;
    pub const imagecolor3: usize = 0xa58;
    pub const imagerectoffset: usize = 0xa6c;
    pub const imagerectsize: usize = 0xa74;
    pub const imagetransparency: usize = 0xa7c;
    pub const inputsink: usize = 0x334;
    pub const interactable: usize = 0x343;
    pub const isnotoccluded: usize = 0x11d;
    pub const layoutorder: usize = 0x314;
    pub const localizedimagecontent: usize = 0x9e8;
    pub const modal: usize = 0x6ad;
    pub const mousebutton1clickconnectioncount: usize = 0x690;
    pub const mousebutton1downconnectioncount: usize = 0x694;
    pub const mousebutton1upconnectioncount: usize = 0x698;
    pub const mousebutton2clickconnectioncount: usize = 0x69c;
    pub const mousebutton2downconnectioncount: usize = 0x6a0;
    pub const mousebutton2upconnectioncount: usize = 0x6a4;
    pub const mouseenterconnectioncount: usize = 0x318;
    pub const mouseleaveconnectioncount: usize = 0x31c;
    pub const mousemovedconnectioncount: usize = 0x320;
    pub const mousewheelbackwardconnectioncount: usize = 0x324;
    pub const mousewheelforwardconnectioncount: usize = 0x328;
    pub const name: usize = 0x68;
    pub const nextselectiondown: usize = 0x258;
    pub const nextselectionleft: usize = 0x268;
    pub const nextselectionright: usize = 0x278;
    pub const nextselectionup: usize = 0x288;
    pub const parent: usize = 0x60;
    pub const position: usize = 0x2a8;
    pub const predictionmode: usize = 0x97;
    pub const presshapticeffect: usize = 0x678;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const resamplemode: usize = 0xa80;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const rotation: usize = 0x32c;
    pub const sandboxed: usize = 0x94;
    pub const scaletype: usize = 0xa84;
    pub const selectable: usize = 0x344;
    pub const selected: usize = 0x6ae;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const selectionimageobject: usize = 0x298;
    pub const selectionorder: usize = 0x330;
    pub const selectionrect2d: usize = 0x2b8;
    pub const sink: usize = 0x334;
    pub const size: usize = 0x2c8;
    pub const sizeconstraint: usize = 0x338;
    pub const slicecenter: usize = 0xa38;
    pub const slicescale: usize = 0xa88;
    pub const style: usize = 0x6a8;
    pub const tilesize: usize = 0xa48;
    pub const totalgroupscale: usize = 0x118;
    pub const visible: usize = 0x345;
    pub const zindex: usize = 0x33c;
}
pub mod imagehandleadornment {
    pub const adorncullingmode: usize = 0x13c;
    pub const adornee: usize = 0xd8;
    pub const alwaysontop: usize = 0x144;
    pub const archivable: usize = 0x94;
    pub const cframe: usize = 0x100;
    pub const color: usize = 0xc0;
    pub const color3: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const doublesided: usize = 0x1c0;
    pub const gizmoreference: usize = 0xf0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const size: usize = 0x1b8;
    pub const sizerelativeoffset: usize = 0x130;
    pub const transparency: usize = 0xcc;
    pub const visible: usize = 0xd0;
    pub const zindex: usize = 0x140;
}
pub mod imagelabel {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const active: usize = 0x340;
    pub const anchorpoint: usize = 0x2f0;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const automaticsize: usize = 0x2f8;
    pub const backgroundcolor3: usize = 0x2d8;
    pub const backgroundtransparency: usize = 0x2fc;
    pub const bordercolor: usize = 0x2e4;
    pub const bordercolor3: usize = 0x2e4;
    pub const bordermode: usize = 0x300;
    pub const bordersizepixel: usize = 0x304;
    pub const clipsdescendants: usize = 0x341;
    pub const contentimagesize: usize = 0x78c;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const dragbeginconnectioncount: usize = 0x308;
    pub const draggable: usize = 0x342;
    pub const dragstoppedconnectioncount: usize = 0x30c;
    pub const guistate: usize = 0x310;
    pub const imagecolor3: usize = 0x780;
    pub const imagerectoffset: usize = 0x794;
    pub const imagerectsize: usize = 0x79c;
    pub const imagetransparency: usize = 0x7a4;
    pub const inputsink: usize = 0x334;
    pub const interactable: usize = 0x343;
    pub const isnotoccluded: usize = 0x11d;
    pub const layoutorder: usize = 0x314;
    pub const localizedimagecontent: usize = 0x738;
    pub const mouseenterconnectioncount: usize = 0x318;
    pub const mouseleaveconnectioncount: usize = 0x31c;
    pub const mousemovedconnectioncount: usize = 0x320;
    pub const mousewheelbackwardconnectioncount: usize = 0x324;
    pub const mousewheelforwardconnectioncount: usize = 0x328;
    pub const name: usize = 0x68;
    pub const nextselectiondown: usize = 0x258;
    pub const nextselectionleft: usize = 0x268;
    pub const nextselectionright: usize = 0x278;
    pub const nextselectionup: usize = 0x288;
    pub const parent: usize = 0x60;
    pub const position: usize = 0x2a8;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const resamplemode: usize = 0x7a8;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const rotation: usize = 0x32c;
    pub const sandboxed: usize = 0x94;
    pub const scaletype: usize = 0x7ac;
    pub const selectable: usize = 0x344;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const selectionimageobject: usize = 0x298;
    pub const selectionorder: usize = 0x330;
    pub const selectionrect2d: usize = 0x2b8;
    pub const sink: usize = 0x334;
    pub const size: usize = 0x2c8;
    pub const sizeconstraint: usize = 0x338;
    pub const slicecenter: usize = 0x760;
    pub const slicescale: usize = 0x7b0;
    pub const tilesize: usize = 0x770;
    pub const totalgroupscale: usize = 0x118;
    pub const visible: usize = 0x345;
    pub const zindex: usize = 0x33c;
}
pub mod imagescreencaptureservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod incrementalpatchbuilder {
    pub const addpathstobundle: usize = 0xb0;
    pub const archivable: usize = 0x94;
    pub const builddebounceperiod: usize = 0x170;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const highcompression: usize = 0xb1;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const serializepatch: usize = 0xb2;
    pub const usefilelevelcompressioninsteadofchunk: usize = 0xb3;
    pub const zstdcompression: usize = 0xb4;
}
pub mod inputaction {
    pub const archivable: usize = 0x94;
    pub const boolstate: usize = 0x108;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const direction1dstate: usize = 0x108;
    pub const direction2dstate: usize = 0x108;
    pub const direction3dstate: usize = 0x108;
    pub const displayname: usize = 0xa0;
    pub const enabled: usize = 0xec;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const preferredbinding: usize = 0xb8;
    pub const sandboxed: usize = 0x94;
    pub const r#type: usize = 0xe8;
    pub const viewportpositionstate: usize = 0x108;
}
pub mod inputactionlabel {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const active: usize = 0x340;
    pub const anchorpoint: usize = 0x2f0;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const automaticsize: usize = 0x2f8;
    pub const backgroundcolor3: usize = 0x2d8;
    pub const backgroundtransparency: usize = 0x2fc;
    pub const bordercolor: usize = 0x2e4;
    pub const bordercolor3: usize = 0x2e4;
    pub const bordermode: usize = 0x300;
    pub const bordersizepixel: usize = 0x304;
    pub const clipsdescendants: usize = 0x341;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const dragbeginconnectioncount: usize = 0x308;
    pub const draggable: usize = 0x342;
    pub const dragstoppedconnectioncount: usize = 0x30c;
    pub const fontface: usize = 0x6b0;
    pub const guistate: usize = 0x310;
    pub const imagecolor3: usize = 0x6b8;
    pub const imagetransparency: usize = 0x6d0;
    pub const inputaction: usize = 0x6a0;
    pub const inputsink: usize = 0x334;
    pub const interactable: usize = 0x343;
    pub const isnotoccluded: usize = 0x11d;
    pub const layoutorder: usize = 0x314;
    pub const mouseenterconnectioncount: usize = 0x318;
    pub const mouseleaveconnectioncount: usize = 0x31c;
    pub const mousemovedconnectioncount: usize = 0x320;
    pub const mousewheelbackwardconnectioncount: usize = 0x324;
    pub const mousewheelforwardconnectioncount: usize = 0x328;
    pub const name: usize = 0x68;
    pub const nextselectiondown: usize = 0x258;
    pub const nextselectionleft: usize = 0x268;
    pub const nextselectionright: usize = 0x278;
    pub const nextselectionup: usize = 0x288;
    pub const parent: usize = 0x60;
    pub const position: usize = 0x2a8;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const resolvedtext: usize = 0x688;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const rotation: usize = 0x32c;
    pub const sandboxed: usize = 0x94;
    pub const selectable: usize = 0x344;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const selectionimageobject: usize = 0x298;
    pub const selectionorder: usize = 0x330;
    pub const selectionrect2d: usize = 0x2b8;
    pub const sink: usize = 0x334;
    pub const size: usize = 0x2c8;
    pub const sizeconstraint: usize = 0x338;
    pub const textcolor3: usize = 0x6c4;
    pub const textsize: usize = 0x6d4;
    pub const texttransparency: usize = 0x6d8;
    pub const textwrapped: usize = 0x6e4;
    pub const textxalignment: usize = 0x6dc;
    pub const textyalignment: usize = 0x6e0;
    pub const totalgroupscale: usize = 0x118;
    pub const visible: usize = 0x345;
    pub const zindex: usize = 0x33c;
}
pub mod inputbinding {
    pub const archivable: usize = 0x94;
    pub const backward: usize = 0x11c;
    pub const clampmagnitudetoone: usize = 0x158;
    pub const datacost: usize = 0xb0;
    pub const deadzone: usize = 0x10c;
    pub const definescapabilities: usize = 0x94;
    pub const displayimage: usize = 0xa0;
    pub const displayname: usize = 0xc8;
    pub const down: usize = 0x120;
    pub const forward: usize = 0x124;
    pub const keycode: usize = 0x128;
    pub const left: usize = 0x12c;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const pointerindex: usize = 0x130;
    pub const predictionmode: usize = 0x97;
    pub const pressedthreshold: usize = 0x134;
    pub const primarymodifier: usize = 0x138;
    pub const releasedthreshold: usize = 0x134;
    pub const releasedthresholdstorage: usize = 0x13c;
    pub const responsecurve: usize = 0x140;
    pub const right: usize = 0x144;
    pub const sandboxed: usize = 0x94;
    pub const scale: usize = 0x148;
    pub const secondarymodifier: usize = 0x14c;
    pub const r#type: usize = 0x150;
    pub const uibutton: usize = 0xe0;
    pub const uimodifier: usize = 0xf0;
    pub const up: usize = 0x154;
    pub const vector2scale: usize = 0x114;
    pub const vector3scale: usize = 0x100;
}
pub mod inputcontext {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa4;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const priority: usize = 0xa0;
    pub const sandboxed: usize = 0x94;
    pub const sink: usize = 0xa5;
}
pub mod inputdebugservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod inputobject {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const delta: usize = 0xa0;
    pub const keycode: usize = 0xac;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const userinputstate: usize = 0xb0;
    pub const userinputtype: usize = 0xb4;
}
pub mod inputreplayservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod insertservice {
    pub const allowinsertfreemodels: usize = 0xa1;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod instance {
    pub const archivable: usize = 0x94;
    pub const childrenholder: usize = 0x70;
    pub const childrenstart: usize = 0x70;
    pub const classdescriptor: usize = 0x18;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const flagsbyte: usize = 0x94;
    pub const name: usize = 0x68;
    pub const namecontainer: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod instanceadornment {
    pub const adornee: usize = 0xd8;
    pub const archivable: usize = 0x94;
    pub const color: usize = 0xc0;
    pub const color3: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const transparency: usize = 0xcc;
    pub const visible: usize = 0xd0;
}
pub mod instanceextensionsservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod instanceflagmasks {
    pub const archivablemask: usize = 0x8;
    pub const capabilitiesmask: usize = 0x10;
}
pub mod instanceregistryservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod intconstrainedvalue {
    pub const archivable: usize = 0x94;
    pub const constrainedvalue: usize = 0xb0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const maxvalue: usize = 0xa0;
    pub const minvalue: usize = 0xa8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const value: usize = 0xb0;
}
pub mod integrityservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod intentservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod internalmessagingservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod internalmessagingserviceverifier {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod internalsyncitem {
    pub const archivable: usize = 0x94;
    pub const autosync: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xc1;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const path: usize = 0x98;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const target: usize = 0xb0;
}
pub mod internalsyncservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod intersectoperation {
    pub const archivable: usize = 0x94;
    pub const assetid: usize = 0x2e0;
    pub const audiocancollide: usize = 0x117;
    pub const backparama: usize = 0xa8;
    pub const backparamb: usize = 0xac;
    pub const backsurface: usize = 0xb0;
    pub const backsurfaceinput: usize = 0xb4;
    pub const bottomparama: usize = 0xb8;
    pub const bottomparamb: usize = 0xbc;
    pub const bottomsurface: usize = 0xc0;
    pub const bottomsurfaceinput: usize = 0xc4;
    pub const brickcolor: usize = 0x114;
    pub const castshadow: usize = 0x118;
    pub const childdata: usize = 0x308;
    pub const childdata2: usize = 0x358;
    pub const collisionfidelity: usize = 0x228;
    pub const color: usize = 0x114;
    pub const componentindex: usize = 0x370;
    pub const content: usize = 0x2e0;
    pub const convexdecompholder: usize = 0x1b0;
    pub const datacost: usize = 0xb0;
    pub const dcdpropertydata: usize = 0x320;
    pub const definescapabilities: usize = 0x94;
    pub const formfactor: usize = 0x374;
    pub const frontparama: usize = 0xc8;
    pub const frontparamb: usize = 0xcc;
    pub const frontsurface: usize = 0xd0;
    pub const frontsurfaceinput: usize = 0xd4;
    pub const inertiamigrated: usize = 0x230;
    pub const initialsize: usize = 0x1f8;
    pub const leftparama: usize = 0xd8;
    pub const leftparamb: usize = 0xdc;
    pub const leftsurface: usize = 0xe0;
    pub const leftsurfaceinput: usize = 0xe4;
    pub const localtransparencymodifier: usize = 0xe8;
    pub const locked: usize = 0x119;
    pub const massless: usize = 0x11a;
    pub const meshdata: usize = 0x338;
    pub const meshdata2: usize = 0x368;
    pub const meshsize: usize = 0x1f8;
    pub const name: usize = 0x68;
    pub const offcentered: usize = 0x384;
    pub const parent: usize = 0x60;
    pub const pcdrequestid: usize = 0x228;
    pub const physicalconfigdata: usize = 0x1b0;
    pub const predictionmode: usize = 0x97;
    pub const reflectance: usize = 0xec;
    pub const renderfidelity: usize = 0x378;
    pub const rightparama: usize = 0xf0;
    pub const rightparamb: usize = 0xf4;
    pub const rightsurface: usize = 0xf8;
    pub const rightsurfaceinput: usize = 0xfc;
    pub const sandboxed: usize = 0x94;
    pub const smoothingangle: usize = 0x37c;
    pub const solidmeshholder: usize = 0x2a0;
    pub const topparama: usize = 0x100;
    pub const topparamb: usize = 0x104;
    pub const topsurface: usize = 0x108;
    pub const topsurfaceinput: usize = 0x10c;
    pub const transparency: usize = 0x110;
    pub const trianglecount: usize = 0x380;
    pub const unscaledcofm: usize = 0x204;
    pub const unscaledvolinertiadiags: usize = 0x210;
    pub const unscaledvolinertiaoffdiags: usize = 0x21c;
    pub const unscaledvolume: usize = 0x22c;
    pub const usepartcolor: usize = 0x385;
}
pub mod intvalue {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const value: usize = 0xa0;
}
pub mod inventorypages {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isfinished: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod ixpservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod jointinstance {
    pub const active: usize = 0x130;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod jointsservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod keyboardservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod keyframe {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const time: usize = 0xa0;
}
pub mod keyframemarker {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const value: usize = 0xa0;
}
pub mod keyframesequence {
    pub const archivable: usize = 0x94;
    pub const authoredhipheight: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const guid: usize = 0xa4;
    pub const guidbinarystring: usize = 0xa4;
    pub const r#loop: usize = 0xb4;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const priority: usize = 0xa0;
    pub const sandboxed: usize = 0x94;
}
pub mod keyframesequenceprovider {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod layercollector {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x260;
    pub const inputsinkenabled: usize = 0x258;
    pub const isnotoccluded: usize = 0x11d;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const resetonspawn: usize = 0x261;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const sandboxed: usize = 0x94;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const tabkeyboardnavigation: usize = 0x262;
    pub const totalgroupscale: usize = 0x118;
    pub const zindexbehavior: usize = 0x25c;
}
pub mod light {
    pub const archivable: usize = 0x94;
    pub const brightness: usize = 0xb4;
    pub const color: usize = 0xa8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xb8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const shadows: usize = 0xb9;
}
pub mod lighting {
    pub const ambient: usize = 0xb8;
    pub const ambientocclusionintensity: usize = 0x100;
    pub const archivable: usize = 0x94;
    pub const atmosphere: usize = 0x1cc;
    pub const brightness: usize = 0x104;
    pub const clocktime: usize = 0xb0;
    pub const colorshift_bottom: usize = 0xc4;
    pub const colorshift_top: usize = 0xd0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const environmentdiffusescale: usize = 0x108;
    pub const environmentspecularscale: usize = 0x10c;
    pub const exposurecompensation: usize = 0x110;
    pub const extendlightrangeto120: usize = 0x114;
    pub const fogcolor: usize = 0xdc;
    pub const fogend: usize = 0x118;
    pub const fogstart: usize = 0x11c;
    pub const geographiclatitude: usize = 0x120;
    pub const globalshadows: usize = 0x134;
    pub const lightattenuationmode: usize = 0x124;
    pub const lightingstyle: usize = 0x128;
    pub const name: usize = 0x68;
    pub const outdoorambient: usize = 0xe8;
    pub const outlines: usize = 0x135;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const prioritizelightingquality: usize = 0x136;
    pub const sandboxed: usize = 0x94;
    pub const shadowcolor: usize = 0xf4;
    pub const shadowsoftness: usize = 0x12c;
    pub const sky: usize = 0x1bc;
    pub const technology: usize = 0x130;
}
pub mod lightingparameters {
    pub const geographiclatitude: usize = 0x120;
    pub const lightcolor: usize = 0x14c;
    pub const lightdirection: usize = 0x158;
    pub const moonposition: usize = 0x174;
    pub const skyambient: usize = 0x140;
    pub const skyambient2: usize = 0xffffffffffffffff;
    pub const source: usize = 0x164;
    pub const sunposition: usize = 0x168;
    pub const truemoonposition: usize = 0x174;
    pub const truesunposition: usize = 0x168;
}
pub mod linearvelocity {
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0xf8;
    pub const attachment1: usize = 0x118;
    pub const color: usize = 0xd8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa1;
    pub const linedirection: usize = 0x180;
    pub const maxaxesforce: usize = 0x220;
    pub const maxplanaraxesforce: usize = 0x1b0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const primarytangentaxis: usize = 0x1e8;
    pub const reactionforceenabled: usize = 0x15c;
    pub const sandboxed: usize = 0x94;
    pub const secondarytangentaxis: usize = 0x1f4;
    pub const vectorvelocity: usize = 0x22c;
    pub const velocityconstraintmode: usize = 0x158;
    pub const visible: usize = 0xdc;
}
pub mod lineforce {
    pub const applyatcenterofmass: usize = 0x160;
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0xf8;
    pub const attachment1: usize = 0x118;
    pub const color: usize = 0xd8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa1;
    pub const inversesquarelaw: usize = 0x161;
    pub const magnitude: usize = 0x158;
    pub const maxforce: usize = 0x15c;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const reactionforceenabled: usize = 0x162;
    pub const sandboxed: usize = 0x94;
    pub const visible: usize = 0xdc;
}
pub mod linehandleadornment {
    pub const adorncullingmode: usize = 0x13c;
    pub const adornee: usize = 0xd8;
    pub const alwaysontop: usize = 0x144;
    pub const archivable: usize = 0x94;
    pub const cframe: usize = 0x100;
    pub const color: usize = 0xc0;
    pub const color3: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const gizmoreference: usize = 0xf0;
    pub const length: usize = 0x18c;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const sizerelativeoffset: usize = 0x130;
    pub const thickness: usize = 0x190;
    pub const transparency: usize = 0xcc;
    pub const visible: usize = 0xd0;
    pub const zindex: usize = 0x140;
}
pub mod linkedinstanceservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod linkingservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod loadedfile {
}
pub mod loadedfileservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod localizationservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const forceplaymodegamelocaleid: usize = 0xb0;
    pub const forceplaymoderobloxlocaleid: usize = 0xc8;
    pub const gamesourcelanguageid: usize = 0xe0;
    pub const isimagecaptureenabled: usize = 0x108;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const robloxforceplaymodegamelocaleid: usize = 0xb0;
    pub const robloxforceplaymoderobloxlocaleid: usize = 0xc8;
    pub const sandboxed: usize = 0x94;
    pub const shouldusecloudtable: usize = 0x109;
    pub const shoulduseimagelocalizationtable: usize = 0x10a;
}
pub mod localizationtable {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const developmentlanguage: usize = 0xa0;
    pub const isexemptfromugcanalytics: usize = 0xc8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const root: usize = 0xb8;
    pub const sandboxed: usize = 0x94;
    pub const sourcelocaleid: usize = 0xa0;
}
pub mod localscript {
    pub const archivable: usize = 0x94;
    pub const cachedremotesource: usize = 0xa0;
    pub const cachedremotesourceloadstate: usize = 0xd0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const disabled: usize = 0x10c;
    pub const enabled: usize = 0x10c;
    pub const hasassociateddrafts: usize = 0xd4;
    pub const isdifferentfromfilesystem: usize = 0xd5;
    pub const isplayerscript: usize = 0xd6;
    pub const linkedsource: usize = 0xe8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const runcontext: usize = 0x108;
    pub const sandboxed: usize = 0x94;
    pub const sandboxedsource: usize = 0xd8;
    pub const scriptguid: usize = 0xb8;
    pub const source: usize = 0x160;
}
pub mod localstorageservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod loddataentity {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const entitylodenabled: usize = 0x140;
    pub const entitymodelsize: usize = 0x118;
    pub const entityposition: usize = 0xe8;
    pub const entityscale: usize = 0x124;
    pub const entitysource: usize = 0xb8;
    pub const entityvisible: usize = 0x141;
    pub const isslimenabled: usize = 0x142;
    pub const name: usize = 0x68;
    pub const normalizationscale: usize = 0x130;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const slimanimationsource: usize = 0xc8;
    pub const slimreplicationtimestampsec: usize = 0xe0;
    pub const transcoderfailurereason: usize = 0xa0;
    pub const transcoderstatus: usize = 0x13c;
}
pub mod loddataservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod logger {
    pub const fullpath: usize = 0x58;
    pub const name: usize = 0x70;
}
pub mod loginservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod logreporterservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod logservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod lruholder {
    pub const memenforcedlrucache: usize = 0x20;
}
pub mod luasettings {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod luasourcecontainer {
    pub const archivable: usize = 0x94;
    pub const cachedremotesource: usize = 0xa0;
    pub const cachedremotesourceloadstate: usize = 0xd0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const hasassociateddrafts: usize = 0xd4;
    pub const isdifferentfromfilesystem: usize = 0xd5;
    pub const isplayerscript: usize = 0xd6;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const sandboxedsource: usize = 0xd8;
    pub const scriptguid: usize = 0xb8;
}
pub mod luauexpression {
}
pub mod luauexpressionservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod luawebservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod makeupdescription {
    pub const archivable: usize = 0x94;
    pub const assetid: usize = 0xa8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const instance: usize = 0x98;
    pub const makeuptype: usize = 0xb0;
    pub const name: usize = 0x68;
    pub const order: usize = 0xb4;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod manualglue {
    pub const active: usize = 0x130;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod manualsurfacejointinstance {
    pub const active: usize = 0x130;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod manualweld {
    pub const active: usize = 0x130;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod markercurve {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod marketplaceservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod matchmakingservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod materialcolors {
    pub const asphalt: usize = 0x30;
    pub const basalt: usize = 0x27;
    pub const brick: usize = 0xf;
    pub const cobblestone: usize = 0x33;
    pub const concrete: usize = 0xc;
    pub const crackedlava: usize = 0x2d;
    pub const glacier: usize = 0x1b;
    pub const grass: usize = 0x6;
    pub const ground: usize = 0x2a;
    pub const ice: usize = 0x36;
    pub const leafygrass: usize = 0x39;
    pub const limestone: usize = 0x3f;
    pub const mud: usize = 0x24;
    pub const pavement: usize = 0x42;
    pub const rock: usize = 0x18;
    pub const salt: usize = 0x3c;
    pub const sand: usize = 0x12;
    pub const sandstone: usize = 0x21;
    pub const slate: usize = 0x9;
    pub const snow: usize = 0x1e;
    pub const woodplanks: usize = 0x15;
}
pub mod materialservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const use2022materials: usize = 0x478;
    pub const use2022materialsxml: usize = 0x478;
}
pub mod materialvariant {
    pub const alphamode: usize = 0x1b8;
    pub const archivable: usize = 0x94;
    pub const avgmetalness: usize = 0x1bc;
    pub const avgroughness: usize = 0x1c0;
    pub const basematerial: usize = 0x1c4;
    pub const colormapcontent: usize = 0xa0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const emissivemaskcontent: usize = 0xc8;
    pub const emissivestrength: usize = 0x1c8;
    pub const emissivetint: usize = 0x1ac;
    pub const materialpattern: usize = 0x1cc;
    pub const metalnessmapcontent: usize = 0xf0;
    pub const name: usize = 0x68;
    pub const normalmapcontent: usize = 0x118;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const roughnessmapcontent: usize = 0x140;
    pub const sandboxed: usize = 0x94;
    pub const studspertile: usize = 0x1d0;
    pub const texturepack: usize = 0x168;
    pub const texturepackcontent: usize = 0x168;
}
pub mod memenforcedlrucache {
    pub const head: usize = 0x8;
}
pub mod memorystoredistributedcounter {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod memorystorehashmap {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod memorystorehashmappages {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isfinished: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod memorystorequeue {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod memorystoreservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod memorystoresortedmap {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod memstorageconnection {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod memstorageservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod meshcontentprovider {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const lruholder: usize = 0xc0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod meshpart {
    pub const archivable: usize = 0x94;
    pub const audiocancollide: usize = 0x117;
    pub const backparama: usize = 0xa8;
    pub const backparamb: usize = 0xac;
    pub const backsurface: usize = 0xb0;
    pub const backsurfaceinput: usize = 0xb4;
    pub const bottomparama: usize = 0xb8;
    pub const bottomparamb: usize = 0xbc;
    pub const bottomsurface: usize = 0xc0;
    pub const bottomsurfaceinput: usize = 0xc4;
    pub const brickcolor: usize = 0x114;
    pub const castshadow: usize = 0x118;
    pub const collisionfidelity: usize = 0x228;
    pub const color: usize = 0x114;
    pub const convexdecompholder: usize = 0x1b0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const doublesided: usize = 0x34c;
    pub const frontparama: usize = 0xc8;
    pub const frontparamb: usize = 0xcc;
    pub const frontsurface: usize = 0xd0;
    pub const frontsurfaceinput: usize = 0xd4;
    pub const hasjointoffset: usize = 0x34d;
    pub const hasskinnedmesh: usize = 0x34e;
    pub const inertiamigrated: usize = 0x230;
    pub const initialsize: usize = 0x1f8;
    pub const jointoffset: usize = 0x338;
    pub const leftparama: usize = 0xd8;
    pub const leftparamb: usize = 0xdc;
    pub const leftsurface: usize = 0xe0;
    pub const leftsurfaceinput: usize = 0xe4;
    pub const localtransparencymodifier: usize = 0xe8;
    pub const locked: usize = 0x119;
    pub const massless: usize = 0x11a;
    pub const meshcontent: usize = 0x2e0;
    pub const meshid: usize = 0x2e0;
    pub const meshsize: usize = 0x1f8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const pcdrequestid: usize = 0x228;
    pub const physicalconfigdata: usize = 0x1b0;
    pub const predictionmode: usize = 0x97;
    pub const reflectance: usize = 0xec;
    pub const renderfidelity: usize = 0x344;
    pub const renderfidelityreplicate: usize = 0x344;
    pub const rightparama: usize = 0xf0;
    pub const rightparamb: usize = 0xf4;
    pub const rightsurface: usize = 0xf8;
    pub const rightsurfaceinput: usize = 0xfc;
    pub const sandboxed: usize = 0x94;
    pub const solidmeshholder: usize = 0x2a0;
    pub const texturecontent: usize = 0x308;
    pub const textureid: usize = 0x308;
    pub const topparama: usize = 0x100;
    pub const topparamb: usize = 0x104;
    pub const topsurface: usize = 0x108;
    pub const topsurfaceinput: usize = 0x10c;
    pub const transparency: usize = 0x110;
    pub const unscaledcofm: usize = 0x204;
    pub const unscaledvolinertiadiags: usize = 0x210;
    pub const unscaledvolinertiaoffdiags: usize = 0x21c;
    pub const unscaledvolume: usize = 0x22c;
    pub const vertexcount: usize = 0x348;
}
pub mod message {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const text: usize = 0xa0;
}
pub mod messagebusconnection {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod messagebusservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod messagingservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod microprofilerservice {
    pub const archivable: usize = 0x94;
    pub const contextlabel: usize = 0xa8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod mlmodeldeliveryservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod mlservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod mlsession {
}
pub mod model {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const levelofdetail: usize = 0x134;
    pub const lodentity: usize = 0xa8;
    pub const modelmeshcframe: usize = 0xf8;
    pub const modelmeshdata: usize = 0xd8;
    pub const modelmeshsize: usize = 0x128;
    pub const modelstreamingmode: usize = 0x138;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const primarypart: usize = 0xb8;
    pub const sandboxed: usize = 0x94;
    pub const scale: usize = 0x13c;
    pub const scalefactor: usize = 0x13c;
    pub const slimanimationtarget: usize = 0xc8;
    pub const slimhash: usize = 0xe0;
    pub const slimnormalizationdata: usize = 0xe8;
    pub const worldpivotdata: usize = 0xf0;
}
pub mod modelinfoservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod moderationservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod modulescript {
    pub const archivable: usize = 0x94;
    pub const cachedremotesource: usize = 0xa0;
    pub const cachedremotesourceloadstate: usize = 0xd0;
    pub const confidential: usize = 0x150;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const hasassociateddrafts: usize = 0xd4;
    pub const isdifferentfromfilesystem: usize = 0xd5;
    pub const isplayerscript: usize = 0xd6;
    pub const linkedsource: usize = 0xe8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const sandboxedsource: usize = 0xd8;
    pub const scriptguid: usize = 0xb8;
    pub const source: usize = 0x108;
    pub const unrestrictedrequireallowed: usize = 0x120;
}
pub mod momentsservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod motor {
    pub const active: usize = 0x130;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod motor6d {
    pub const active: usize = 0x130;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa0;
    pub const enableskinning: usize = 0x198;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod motorfeature {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const faceid: usize = 0x98;
    pub const inout: usize = 0x9c;
    pub const leftright: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const topbottom: usize = 0xa4;
}
pub mod mouse {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const icon: usize = 0xa0;
    pub const iconcontent: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const targetfilter: usize = 0xc8;
}
pub mod mouseservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod multipledocumentinterfaceinstance {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod navigationgenerator {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod navigationlink {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod navigationmodifier {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod navigationservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod negateoperation {
    pub const archivable: usize = 0x94;
    pub const assetid: usize = 0x2e0;
    pub const audiocancollide: usize = 0x117;
    pub const backparama: usize = 0xa8;
    pub const backparamb: usize = 0xac;
    pub const backsurface: usize = 0xb0;
    pub const backsurfaceinput: usize = 0xb4;
    pub const bottomparama: usize = 0xb8;
    pub const bottomparamb: usize = 0xbc;
    pub const bottomsurface: usize = 0xc0;
    pub const bottomsurfaceinput: usize = 0xc4;
    pub const brickcolor: usize = 0x114;
    pub const castshadow: usize = 0x118;
    pub const childdata: usize = 0x308;
    pub const childdata2: usize = 0x358;
    pub const collisionfidelity: usize = 0x228;
    pub const color: usize = 0x114;
    pub const componentindex: usize = 0x370;
    pub const content: usize = 0x2e0;
    pub const convexdecompholder: usize = 0x1b0;
    pub const datacost: usize = 0xb0;
    pub const dcdpropertydata: usize = 0x320;
    pub const definescapabilities: usize = 0x94;
    pub const formfactor: usize = 0x374;
    pub const frontparama: usize = 0xc8;
    pub const frontparamb: usize = 0xcc;
    pub const frontsurface: usize = 0xd0;
    pub const frontsurfaceinput: usize = 0xd4;
    pub const inertiamigrated: usize = 0x230;
    pub const initialsize: usize = 0x1f8;
    pub const leftparama: usize = 0xd8;
    pub const leftparamb: usize = 0xdc;
    pub const leftsurface: usize = 0xe0;
    pub const leftsurfaceinput: usize = 0xe4;
    pub const localtransparencymodifier: usize = 0xe8;
    pub const locked: usize = 0x119;
    pub const massless: usize = 0x11a;
    pub const meshdata: usize = 0x338;
    pub const meshdata2: usize = 0x368;
    pub const meshsize: usize = 0x1f8;
    pub const name: usize = 0x68;
    pub const offcentered: usize = 0x384;
    pub const parent: usize = 0x60;
    pub const pcdrequestid: usize = 0x228;
    pub const physicalconfigdata: usize = 0x1b0;
    pub const predictionmode: usize = 0x97;
    pub const previousoperation: usize = 0x3d0;
    pub const reflectance: usize = 0xec;
    pub const renderfidelity: usize = 0x378;
    pub const rightparama: usize = 0xf0;
    pub const rightparamb: usize = 0xf4;
    pub const rightsurface: usize = 0xf8;
    pub const rightsurfaceinput: usize = 0xfc;
    pub const sandboxed: usize = 0x94;
    pub const smoothingangle: usize = 0x37c;
    pub const solidmeshholder: usize = 0x2a0;
    pub const topparama: usize = 0x100;
    pub const topparamb: usize = 0x104;
    pub const topsurface: usize = 0x108;
    pub const topsurfaceinput: usize = 0x10c;
    pub const transparency: usize = 0x110;
    pub const trianglecount: usize = 0x380;
    pub const unscaledcofm: usize = 0x204;
    pub const unscaledvolinertiadiags: usize = 0x210;
    pub const unscaledvolinertiaoffdiags: usize = 0x21c;
    pub const unscaledvolume: usize = 0x22c;
    pub const usepartcolor: usize = 0x385;
}
pub mod networkclient {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod networkmarker {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod networkpeer {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod networkreplicator {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod networkserver {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod networksettings {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod nocollisionconstraint {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xc0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const part0: usize = 0xa0;
    pub const part1: usize = 0xb0;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod noise {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const noisetype: usize = 0x98;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const seed: usize = 0x9c;
}
pub mod nonreplicatedcsgdictionaryservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod notificationservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isconnected: usize = 0xc0;
    pub const isluachatenabled: usize = 0xc1;
    pub const isluagamedetailsenabled: usize = 0xc2;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const selectedtheme: usize = 0xa8;
}
pub mod number_sequence_keypoint {
    pub const envelope: usize = 0x8;
    pub const time: usize = 0x0;
    pub const value: usize = 0x4;
}
pub mod numberpose {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const easingdirection: usize = 0xa0;
    pub const easingstyle: usize = 0xa4;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const value: usize = 0xb8;
    pub const weight: usize = 0xa8;
}
pub mod numbervalue {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const value: usize = 0xa0;
}
pub mod object {
}
pub mod objectvalue {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const value: usize = 0xa0;
}
pub mod omnirecommendationsservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod opencloudapiv1 {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod opencloudservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod operationgraph {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod ordereddatastore {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod outfitpages {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isfinished: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod packagelink {
    pub const archivable: usize = 0x94;
    pub const autoupdate: usize = 0x10c;
    pub const canautoupdate: usize = 0x10d;
    pub const datacost: usize = 0xb0;
    pub const defaultname: usize = 0xc8;
    pub const definescapabilities: usize = 0x94;
    pub const hasnewversion: usize = 0x10e;
    pub const modifiedstate: usize = 0x108;
    pub const name: usize = 0x68;
    pub const packagecontent: usize = 0xa0;
    pub const packagecontentserialize: usize = 0xa0;
    pub const packageguid: usize = 0xf8;
    pub const packageid: usize = 0xa0;
    pub const packageidserialize: usize = 0xa0;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const serializeddefaultattributes: usize = 0xe0;
    pub const versionidserialize: usize = 0x100;
    pub const versionnumber: usize = 0x100;
}
pub mod packages {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isdehydrated: usize = 0xac;
    pub const name: usize = 0x68;
    pub const overridesrecalculated: usize = 0xad;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const shellpackagescount: usize = 0xa4;
    pub const skippedinstancescount: usize = 0xa8;
}
pub mod packageservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod pages {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isfinished: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod pants {
    pub const archivable: usize = 0x94;
    pub const color3: usize = 0xf8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const outfit1: usize = 0xa8;
    pub const outfit1content: usize = 0xa8;
    pub const outfit2: usize = 0xd0;
    pub const outfit2content: usize = 0xd0;
    pub const pantstemplate: usize = 0xa8;
    pub const pantstemplatecontent: usize = 0xa8;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod parabolaadornment {
    pub const a: usize = 0xe8;
    pub const adornee: usize = 0xd8;
    pub const archivable: usize = 0x94;
    pub const b: usize = 0xec;
    pub const c: usize = 0xf0;
    pub const color: usize = 0xc0;
    pub const color3: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const range: usize = 0xf4;
    pub const sandboxed: usize = 0x94;
    pub const thickness: usize = 0xf8;
    pub const transparency: usize = 0xcc;
    pub const visible: usize = 0xd0;
}
pub mod part {
    pub const archivable: usize = 0x94;
    pub const audiocancollide: usize = 0x117;
    pub const backparama: usize = 0xa8;
    pub const backparamb: usize = 0xac;
    pub const backsurface: usize = 0xb0;
    pub const backsurfaceinput: usize = 0xb4;
    pub const bottomparama: usize = 0xb8;
    pub const bottomparamb: usize = 0xbc;
    pub const bottomsurface: usize = 0xc0;
    pub const bottomsurfaceinput: usize = 0xc4;
    pub const brickcolor: usize = 0x114;
    pub const castshadow: usize = 0x118;
    pub const color: usize = 0x114;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const formfactor: usize = 0x1a8;
    pub const formfactorraw: usize = 0x1a8;
    pub const frontparama: usize = 0xc8;
    pub const frontparamb: usize = 0xcc;
    pub const frontsurface: usize = 0xd0;
    pub const frontsurfaceinput: usize = 0xd4;
    pub const leftparama: usize = 0xd8;
    pub const leftparamb: usize = 0xdc;
    pub const leftsurface: usize = 0xe0;
    pub const leftsurfaceinput: usize = 0xe4;
    pub const localtransparencymodifier: usize = 0xe8;
    pub const locked: usize = 0x119;
    pub const massless: usize = 0x11a;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const reflectance: usize = 0xec;
    pub const rightparama: usize = 0xf0;
    pub const rightparamb: usize = 0xf4;
    pub const rightsurface: usize = 0xf8;
    pub const rightsurfaceinput: usize = 0xfc;
    pub const sandboxed: usize = 0x94;
    pub const shape: usize = 0x1a9;
    pub const topparama: usize = 0x100;
    pub const topparamb: usize = 0x104;
    pub const topsurface: usize = 0x108;
    pub const topsurfaceinput: usize = 0x10c;
    pub const transparency: usize = 0x110;
}
pub mod partadornment {
    pub const adornee: usize = 0xd8;
    pub const archivable: usize = 0x94;
    pub const color: usize = 0xc0;
    pub const color3: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const transparency: usize = 0xcc;
    pub const visible: usize = 0xd0;
}
pub mod participanthandle {
}
pub mod particleemitter {
    pub const acceleration: usize = 0x4d0;
    pub const alphaerosion: usize = 0xa0;
    pub const archivable: usize = 0x94;
    pub const basewarpstrength: usize = 0xe0;
    pub const brightness: usize = 0x52c;
    pub const color: usize = 0x420;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const detailcontent: usize = 0x458;
    pub const detailenabled: usize = 0x578;
    pub const detailrotation: usize = 0x4e4;
    pub const detailrotspeed: usize = 0x4dc;
    pub const detailscrollspeedx: usize = 0x120;
    pub const detailscrollspeedy: usize = 0x160;
    pub const detailsize: usize = 0x1a0;
    pub const detailsquash: usize = 0x1e0;
    pub const detailwarpstrength: usize = 0x220;
    pub const drag: usize = 0x530;
    pub const emissiondirection: usize = 0x534;
    pub const enabled: usize = 0x579;
    pub const flipbookblendframes: usize = 0x57a;
    pub const flipbookframerate: usize = 0x4ec;
    pub const flipbooklayout: usize = 0x538;
    pub const flipbookmode: usize = 0x53c;
    pub const flipbooksizex: usize = 0x540;
    pub const flipbooksizey: usize = 0x544;
    pub const flipbookstartrandom: usize = 0x57b;
    pub const lifetime: usize = 0x4f4;
    pub const lightemission: usize = 0x548;
    pub const lightinfluence: usize = 0x54c;
    pub const localtransparencymodifier: usize = 0x550;
    pub const lockedtopart: usize = 0x57c;
    pub const name: usize = 0x68;
    pub const orientation: usize = 0x554;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const rate: usize = 0x558;
    pub const rotation: usize = 0x504;
    pub const rotspeed: usize = 0x4fc;
    pub const sandboxed: usize = 0x94;
    pub const shape: usize = 0x55c;
    pub const shapeinout: usize = 0x560;
    pub const shapepartial: usize = 0x564;
    pub const shapestyle: usize = 0x568;
    pub const size: usize = 0x260;
    pub const speed: usize = 0x50c;
    pub const spreadangle: usize = 0x514;
    pub const squash: usize = 0x2a0;
    pub const texture: usize = 0x480;
    pub const texturecontent: usize = 0x480;
    pub const timescale: usize = 0x56c;
    pub const transparency: usize = 0x2e0;
    pub const velocityinheritance: usize = 0x570;
    pub const velocityspread: usize = 0x514;
    pub const warpcontent: usize = 0x4a8;
    pub const warpenabled: usize = 0x57d;
    pub const warprotation: usize = 0x524;
    pub const warprotspeed: usize = 0x51c;
    pub const warpscrollspeedx: usize = 0x320;
    pub const warpscrollspeedy: usize = 0x360;
    pub const warpsize: usize = 0x3a0;
    pub const warpsquash: usize = 0x3e0;
    pub const windaffectsdrag: usize = 0x57e;
    pub const zoffset: usize = 0x574;
}
pub mod particleemitter2d {
    pub const acceleration: usize = 0x4e8;
    pub const archivable: usize = 0x94;
    pub const basewarpstrength: usize = 0xd8;
    pub const blend: usize = 0x548;
    pub const brightness: usize = 0x54c;
    pub const color: usize = 0x418;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const detailcontent: usize = 0x450;
    pub const detailenabled: usize = 0x580;
    pub const detailrotation: usize = 0x4f8;
    pub const detailrotspeed: usize = 0x4f0;
    pub const detailscrollspeedx: usize = 0x118;
    pub const detailscrollspeedy: usize = 0x158;
    pub const detailsize: usize = 0x198;
    pub const detailsquash: usize = 0x1d8;
    pub const detailwarpstrength: usize = 0x218;
    pub const drag: usize = 0x550;
    pub const emissionangle: usize = 0x554;
    pub const emissionmode: usize = 0x558;
    pub const emissionoffset: usize = 0x500;
    pub const emissionspread: usize = 0x508;
    pub const enabled: usize = 0x581;
    pub const flipbookblendframes: usize = 0x582;
    pub const flipbookframerate: usize = 0x510;
    pub const flipbooklayout: usize = 0x55c;
    pub const flipbookmode: usize = 0x560;
    pub const flipbooksizex: usize = 0x564;
    pub const flipbooksizey: usize = 0x568;
    pub const flipbookstartrandom: usize = 0x583;
    pub const lifetime: usize = 0x518;
    pub const lightinfluence: usize = 0x56c;
    pub const lockedtoparent: usize = 0x584;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const rate: usize = 0x570;
    pub const rotation: usize = 0x528;
    pub const rotspeed: usize = 0x520;
    pub const sandboxed: usize = 0x94;
    pub const size: usize = 0x258;
    pub const speed: usize = 0x530;
    pub const spreadangle: usize = 0x574;
    pub const squash: usize = 0x298;
    pub const texturecontent: usize = 0x478;
    pub const timescale: usize = 0x578;
    pub const transparency: usize = 0x2d8;
    pub const warpcontent: usize = 0x4a0;
    pub const warpenabled: usize = 0x585;
    pub const warprotation: usize = 0x540;
    pub const warprotspeed: usize = 0x538;
    pub const warpscrollspeedx: usize = 0x318;
    pub const warpscrollspeedy: usize = 0x358;
    pub const warpsize: usize = 0x398;
    pub const warpsquash: usize = 0x3d8;
    pub const zindex: usize = 0x57c;
}
pub mod partoperation {
    pub const archivable: usize = 0x94;
    pub const assetid: usize = 0x2e0;
    pub const audiocancollide: usize = 0x117;
    pub const backparama: usize = 0xa8;
    pub const backparamb: usize = 0xac;
    pub const backsurface: usize = 0xb0;
    pub const backsurfaceinput: usize = 0xb4;
    pub const bottomparama: usize = 0xb8;
    pub const bottomparamb: usize = 0xbc;
    pub const bottomsurface: usize = 0xc0;
    pub const bottomsurfaceinput: usize = 0xc4;
    pub const brickcolor: usize = 0x114;
    pub const castshadow: usize = 0x118;
    pub const childdata: usize = 0x308;
    pub const childdata2: usize = 0x358;
    pub const collisionfidelity: usize = 0x228;
    pub const color: usize = 0x114;
    pub const componentindex: usize = 0x370;
    pub const content: usize = 0x2e0;
    pub const convexdecompholder: usize = 0x1b0;
    pub const datacost: usize = 0xb0;
    pub const dcdpropertydata: usize = 0x320;
    pub const definescapabilities: usize = 0x94;
    pub const formfactor: usize = 0x374;
    pub const frontparama: usize = 0xc8;
    pub const frontparamb: usize = 0xcc;
    pub const frontsurface: usize = 0xd0;
    pub const frontsurfaceinput: usize = 0xd4;
    pub const inertiamigrated: usize = 0x230;
    pub const initialsize: usize = 0x1f8;
    pub const leftparama: usize = 0xd8;
    pub const leftparamb: usize = 0xdc;
    pub const leftsurface: usize = 0xe0;
    pub const leftsurfaceinput: usize = 0xe4;
    pub const localtransparencymodifier: usize = 0xe8;
    pub const locked: usize = 0x119;
    pub const massless: usize = 0x11a;
    pub const meshdata: usize = 0x338;
    pub const meshdata2: usize = 0x368;
    pub const meshsize: usize = 0x1f8;
    pub const name: usize = 0x68;
    pub const offcentered: usize = 0x384;
    pub const parent: usize = 0x60;
    pub const pcdrequestid: usize = 0x228;
    pub const physicalconfigdata: usize = 0x1b0;
    pub const predictionmode: usize = 0x97;
    pub const reflectance: usize = 0xec;
    pub const renderfidelity: usize = 0x378;
    pub const rightparama: usize = 0xf0;
    pub const rightparamb: usize = 0xf4;
    pub const rightsurface: usize = 0xf8;
    pub const rightsurfaceinput: usize = 0xfc;
    pub const sandboxed: usize = 0x94;
    pub const smoothingangle: usize = 0x37c;
    pub const solidmeshholder: usize = 0x2a0;
    pub const topparama: usize = 0x100;
    pub const topparamb: usize = 0x104;
    pub const topsurface: usize = 0x108;
    pub const topsurfaceinput: usize = 0x10c;
    pub const transparency: usize = 0x110;
    pub const trianglecount: usize = 0x380;
    pub const unscaledcofm: usize = 0x204;
    pub const unscaledvolinertiadiags: usize = 0x210;
    pub const unscaledvolinertiaoffdiags: usize = 0x21c;
    pub const unscaledvolume: usize = 0x22c;
    pub const usepartcolor: usize = 0x385;
}
pub mod partoperationasset {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const meshdata: usize = 0xb0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod partyemulatorservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod patchmapping {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const flattentree: usize = 0xc8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const patchid: usize = 0x98;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const targetpath: usize = 0xb0;
}
pub mod path {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod path2d {
    pub const archivable: usize = 0x94;
    pub const closed: usize = 0xe4;
    pub const color3: usize = 0xc8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const selectedcontrolpoint: usize = 0xd4;
    pub const selectedcontrolpointdata: usize = 0x170;
    pub const thickness: usize = 0xd8;
    pub const transparency: usize = 0xdc;
    pub const visible: usize = 0xe5;
    pub const zindex: usize = 0xe0;
}
pub mod path3d {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod pathfindinglink {
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0xb8;
    pub const attachment1: usize = 0xc8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isbidirectional: usize = 0xd8;
    pub const label: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod pathfindingmodifier {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const label: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const passthrough: usize = 0xb8;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod pathfindingservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod performancecontrolservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod permissionsservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod physical_properties {
    pub const acousticabsorption: usize = 0x18;
    pub const density: usize = 0x4;
    pub const elasticity: usize = 0x8;
    pub const elasticityweight: usize = 0x14;
    pub const friction: usize = 0xc;
    pub const frictionweight: usize = 0x10;
}
pub mod physicsactivitysensor {
    pub const active: usize = 0x258;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const position: usize = 0x240;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const size: usize = 0x24c;
    pub const updatetype: usize = 0x98;
}
pub mod physicsservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod physicssettings {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod pickedfile {
}
pub mod pinshortcutservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod pitchshiftsoundeffect {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa4;
    pub const name: usize = 0x68;
    pub const octave: usize = 0xe0;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const priority: usize = 0xa0;
    pub const sandboxed: usize = 0x94;
}
pub mod placeassetidsservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod placesettings {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod placestatsservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod plane {
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0xf8;
    pub const attachment1: usize = 0x118;
    pub const color: usize = 0xd8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa1;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const visible: usize = 0xdc;
}
pub mod planeconstraint {
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0xf8;
    pub const attachment1: usize = 0x118;
    pub const color: usize = 0xd8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa1;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const visible: usize = 0xdc;
}
pub mod platform {
    pub const archivable: usize = 0x94;
    pub const audiocancollide: usize = 0x117;
    pub const backparama: usize = 0xa8;
    pub const backparamb: usize = 0xac;
    pub const backsurface: usize = 0xb0;
    pub const backsurfaceinput: usize = 0xb4;
    pub const bottomparama: usize = 0xb8;
    pub const bottomparamb: usize = 0xbc;
    pub const bottomsurface: usize = 0xc0;
    pub const bottomsurfaceinput: usize = 0xc4;
    pub const brickcolor: usize = 0x114;
    pub const castshadow: usize = 0x118;
    pub const color: usize = 0x114;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const formfactor: usize = 0x1a8;
    pub const formfactorraw: usize = 0x1a8;
    pub const frontparama: usize = 0xc8;
    pub const frontparamb: usize = 0xcc;
    pub const frontsurface: usize = 0xd0;
    pub const frontsurfaceinput: usize = 0xd4;
    pub const leftparama: usize = 0xd8;
    pub const leftparamb: usize = 0xdc;
    pub const leftsurface: usize = 0xe0;
    pub const leftsurfaceinput: usize = 0xe4;
    pub const localtransparencymodifier: usize = 0xe8;
    pub const locked: usize = 0x119;
    pub const massless: usize = 0x11a;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const reflectance: usize = 0xec;
    pub const rightparama: usize = 0xf0;
    pub const rightparamb: usize = 0xf4;
    pub const rightsurface: usize = 0xf8;
    pub const rightsurfaceinput: usize = 0xfc;
    pub const sandboxed: usize = 0x94;
    pub const shape: usize = 0x1a9;
    pub const topparama: usize = 0x100;
    pub const topparamb: usize = 0x104;
    pub const topsurface: usize = 0x108;
    pub const topsurfaceinput: usize = 0x10c;
    pub const transparency: usize = 0x110;
}
pub mod platformcloudstorageservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod platformfriendsservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod platformlibraries {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod player {
    pub const accountage: usize = 0x34c;
    pub const accountagereplicate: usize = 0x34c;
    pub const agechecked: usize = 0x350;
    pub const appearancedidload: usize = 0x3b4;
    pub const archivable: usize = 0x94;
    pub const autojumpenabled: usize = 0x3b5;
    pub const camerafieldofview: usize = 0x354;
    pub const camerafrustumrequested: usize = 0x3b6;
    pub const cameramaxzoomdistance: usize = 0x358;
    pub const cameraminzoomdistance: usize = 0x35c;
    pub const cameramode: usize = 0x360;
    pub const cameraviewportsize: usize = 0x344;
    pub const canloadcharacterappearance: usize = 0x3b7;
    pub const character: usize = 0x288;
    pub const characterappearance: usize = 0xc0;
    pub const characterappearanceid: usize = 0x2f0;
    pub const chararacterregionid: usize = 0x338;
    pub const chatavailabilitystatus: usize = 0xd8;
    pub const chatprivacymode: usize = 0x364;
    pub const cloudeditcameracoordinateframe: usize = 0x308;
    pub const cloudeditplayeractive: usize = 0x3b8;
    pub const countryregioncodereplicate: usize = 0xf0;
    pub const datacomplexitylimit: usize = 0x368;
    pub const datacost: usize = 0xb0;
    pub const dataready: usize = 0x3b9;
    pub const definescapabilities: usize = 0x94;
    pub const devcameraocclusionmode: usize = 0x36c;
    pub const devcomputercameramode: usize = 0x370;
    pub const devcomputermovementmode: usize = 0x374;
    pub const devenablemouselock: usize = 0x3ba;
    pub const devicetrustlevel: usize = 0x380;
    pub const devtouchcameramode: usize = 0x378;
    pub const devtouchmovementmode: usize = 0x37c;
    pub const displayname: usize = 0x108;
    pub const followuserid: usize = 0x2f8;
    pub const followuseridreplicated: usize = 0x2f8;
    pub const frustumstreaming: usize = 0x384;
    pub const gameplaypaused: usize = 0x3bb;
    pub const guest: usize = 0x300;
    pub const hasrobloxsubscription: usize = 0x3bc;
    pub const hasverifiedbadge: usize = 0x3bd;
    pub const healthdisplaydistance: usize = 0x388;
    pub const inputlatency: usize = 0x38c;
    pub const internalcharacterappearanceloaded: usize = 0x3be;
    pub const internalspawneffectplayed: usize = 0x3bf;
    pub const maximumsimulationradius: usize = 0x390;
    pub const membershiptype: usize = 0x394;
    pub const membershiptypereplicate: usize = 0x394;
    pub const mouse: usize = 0x1250;
    pub const name: usize = 0x68;
    pub const namedisplaydistance: usize = 0x398;
    pub const needregionalfallback: usize = 0x3c0;
    pub const neutral: usize = 0x3c1;
    pub const osplatform: usize = 0x120;
    pub const parent: usize = 0x60;
    pub const partyid: usize = 0x138;
    pub const pendingrequestedtool: usize = 0x298;
    pub const platformname: usize = 0x150;
    pub const predictionmode: usize = 0x97;
    pub const presence: usize = 0x39c;
    pub const rawjoindata: usize = 0x168;
    pub const replicationfocus: usize = 0x2a8;
    pub const respawnlocation: usize = 0x2b8;
    pub const sandboxed: usize = 0x94;
    pub const simulationradius: usize = 0x3a0;
    pub const team: usize = 0xffffffffffffffff;
    pub const teamcolor: usize = 0x3a4;
    pub const teleported: usize = 0x3c2;
    pub const teleportedin: usize = 0x3c3;
    pub const thirdpartytextchatrestrictionstatus: usize = 0x3a8;
    pub const unfilteredchat: usize = 0x3c4;
    pub const user: usize = 0xa0;
    pub const userid: usize = 0xb8;
    pub const useridmodereplicate: usize = 0x3ac;
    pub const voicechatvolume: usize = 0x3b0;
    pub const vrdevice: usize = 0x180;
    pub const vrenabled: usize = 0x3c5;
}
pub mod playerdata {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod playerdataservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod playeremulatorservice {
    pub const archivable: usize = 0x94;
    pub const custompoliciesenabled: usize = 0xfc;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const emulatedcountrycode: usize = 0xb0;
    pub const emulatedgamelocale: usize = 0xc8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const playeremulationenabled: usize = 0xfd;
    pub const predictionmode: usize = 0x97;
    pub const prerolladenabled: usize = 0xfe;
    pub const pseudolocalizationenabled: usize = 0xff;
    pub const sandboxed: usize = 0x94;
    pub const serializedemulatedpolicyinfo: usize = 0xe0;
    pub const textelongationfactor: usize = 0xf8;
}
pub mod playergui {
    pub const archivable: usize = 0x94;
    pub const currentscreenorientation: usize = 0x178;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const inputbindingmappingsraw: usize = 0x150;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const screenorientation: usize = 0x17c;
    pub const selectionimageobject: usize = 0x168;
}
pub mod playerhydrationservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod playerlistconfiguration {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x98;
    pub const name: usize = 0x68;
    pub const open: usize = 0x99;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod playermouse {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const icon: usize = 0xa0;
    pub const iconcontent: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const targetfilter: usize = 0xc8;
    pub const workspace: usize = 0x130;
}
pub mod players {
    pub const archivable: usize = 0x94;
    pub const banningenabled: usize = 0x12c;
    pub const bubblechat: usize = 0x35c;
    pub const characterautoloads: usize = 0x12d;
    pub const classicchat: usize = 0x35c;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const localplayer: usize = 0x108;
    pub const maxplayers: usize = 0x120;
    pub const maxplayersinternal: usize = 0x120;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const preferredplayers: usize = 0x124;
    pub const preferredplayersinternal: usize = 0x124;
    pub const respawntime: usize = 0x128;
    pub const sandboxed: usize = 0x94;
    pub const servergithash: usize = 0xa8;
    pub const serverlogprefix: usize = 0xc0;
    pub const usestrafinganimations: usize = 0x12e;
}
pub mod playerscripts {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod playerviewservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod plugin {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const disableuidragdetectordrags: usize = 0xc4;
    pub const hostdatamodeltype: usize = 0xc0;
    pub const isdebuggable: usize = 0xc5;
    pub const multipledocumentinterfaceinstance: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const usesassetinsertiondrag: usize = 0xc6;
}
pub mod pluginaction {
    pub const actionid: usize = 0xa8;
    pub const allowbinding: usize = 0x120;
    pub const archivable: usize = 0x94;
    pub const checked: usize = 0x100;
    pub const datacost: usize = 0xb0;
    pub const defaultshortcut: usize = 0xd0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x101;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const statustip: usize = 0x108;
    pub const text: usize = 0xe8;
    pub const visible: usize = 0x102;
}
pub mod plugincapabilities {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const manifest: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod plugindebugservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod plugindragevent {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const position: usize = 0xa8;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod plugingui {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x260;
    pub const inputsinkenabled: usize = 0x258;
    pub const isnotoccluded: usize = 0x11d;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const plugin: usize = 0x488;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const resetonspawn: usize = 0x261;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const sandboxed: usize = 0x94;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const tabkeyboardnavigation: usize = 0x262;
    pub const title: usize = 0x560;
    pub const totalgroupscale: usize = 0x118;
    pub const zindexbehavior: usize = 0x25c;
}
pub mod pluginguiservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod pluginmanager {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod pluginmanagerinterface {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod pluginmenu {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const icon: usize = 0xd0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const title: usize = 0xe8;
    pub const visible: usize = 0x100;
}
pub mod pluginmouse {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const icon: usize = 0xa0;
    pub const iconcontent: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const targetfilter: usize = 0xc8;
}
pub mod plugintoolbar {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod plugintoolbarbutton {
    pub const archivable: usize = 0x94;
    pub const clickablewhenviewporthidden: usize = 0x100;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x101;
    pub const icon: usize = 0xd8;
    pub const iconcontent: usize = 0xd8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod pointlight {
    pub const archivable: usize = 0x94;
    pub const brightness: usize = 0xb4;
    pub const color: usize = 0xa8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xb8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const range: usize = 0xbc;
    pub const sandboxed: usize = 0x94;
    pub const shadows: usize = 0xb9;
}
pub mod pointsservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod policyservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isluobuserver: usize = 0xa4;
    pub const luobuwhitelisted: usize = 0xa8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod poplatencyservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod pose {
    pub const archivable: usize = 0x94;
    pub const cframe: usize = 0xb8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const easingdirection: usize = 0xa0;
    pub const easingstyle: usize = 0xa4;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const weight: usize = 0xa8;
}
pub mod posebase {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const easingdirection: usize = 0xa0;
    pub const easingstyle: usize = 0xa4;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const weight: usize = 0xa8;
}
pub mod posteffect {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod preloaded {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod primitive {
    pub const assemblyangularvelocity: usize = 0xec;
    pub const assemblylinearvelocity: usize = 0xe0;
    pub const cframe: usize = 0xb0;
    pub const flags: usize = 0x1be;
    pub const flagsbyte: usize = 0x1be;
    pub const orientation: usize = 0xb0;
    pub const position: usize = 0xd4;
    pub const primitiveflags: usize = 0x1be;
    pub const rotation: usize = 0xb0;
    pub const size: usize = 0x1c4;
}
pub mod primitiveflags {
    pub const cancollide: usize = 0x8;
    pub const cancollidemask: usize = 0x8;
}
pub mod prismaticconstraint {
    pub const actuatortype: usize = 0x158;
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0xf8;
    pub const attachment1: usize = 0x118;
    pub const color: usize = 0xd8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa1;
    pub const limitsenabled: usize = 0x188;
    pub const linearresponsiveness: usize = 0x15c;
    pub const lowerlimit: usize = 0x160;
    pub const motormaxacceleration: usize = 0x164;
    pub const motormaxforce: usize = 0x168;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const restitution: usize = 0x16c;
    pub const sandboxed: usize = 0x94;
    pub const servomaxforce: usize = 0x170;
    pub const size: usize = 0x174;
    pub const softlockservouponreachingtarget: usize = 0x189;
    pub const speed: usize = 0x178;
    pub const targetposition: usize = 0x17c;
    pub const upperlimit: usize = 0x180;
    pub const velocity: usize = 0x184;
    pub const visible: usize = 0xdc;
}
pub mod proceduralbehaviorschedulerservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod proceduralmodel {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const dirty: usize = 0x334;
    pub const generationerror: usize = 0x300;
    pub const generator: usize = 0x318;
    pub const levelofdetail: usize = 0x134;
    pub const lodentity: usize = 0xa8;
    pub const modelmeshcframe: usize = 0xf8;
    pub const modelmeshdata: usize = 0xd8;
    pub const modelmeshsize: usize = 0x128;
    pub const modelstreamingmode: usize = 0x138;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const primarypart: usize = 0xb8;
    pub const sandboxed: usize = 0x94;
    pub const scale: usize = 0x13c;
    pub const scalefactor: usize = 0x13c;
    pub const size: usize = 0x328;
    pub const slimanimationtarget: usize = 0xc8;
    pub const slimhash: usize = 0xe0;
    pub const slimnormalizationdata: usize = 0xe8;
    pub const worldpivotdata: usize = 0xf0;
}
pub mod processinstancephysicsservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod projectservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod propertydescriptor {
    pub const getsetimpl: usize = 0xb8;
    pub const ttype: usize = 0x70;
}
pub mod proximityprompt {
    pub const actiontext: usize = 0x98;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x124;
    pub const clickableprompt: usize = 0x125;
    pub const collisiongroup: usize = 0xb0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x126;
    pub const exclusivity: usize = 0x108;
    pub const gamepadkeycode: usize = 0x10c;
    pub const holdduration: usize = 0x110;
    pub const keyboardkeycode: usize = 0x114;
    pub const maxactivationdistance: usize = 0x118;
    pub const maxindicatordistance: usize = 0x11c;
    pub const name: usize = 0x68;
    pub const objecttext: usize = 0xc8;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const requireslineofsight: usize = 0x127;
    pub const rootlocalizationtable: usize = 0xe0;
    pub const sandboxed: usize = 0x94;
    pub const style: usize = 0x120;
    pub const uioffset: usize = 0x100;
}
pub mod proximitypromptservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xc0;
    pub const maxindicatorsvisible: usize = 0xb8;
    pub const maxpromptsvisible: usize = 0xbc;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod publishservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod pvadornment {
    pub const adornee: usize = 0xd8;
    pub const archivable: usize = 0x94;
    pub const color: usize = 0xc0;
    pub const color3: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const transparency: usize = 0xcc;
    pub const visible: usize = 0xd0;
}
pub mod pvinstance {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod pyramidhandleadornment {
    pub const adorncullingmode: usize = 0x13c;
    pub const adornee: usize = 0xd8;
    pub const alwaysontop: usize = 0x144;
    pub const archivable: usize = 0x94;
    pub const cframe: usize = 0x100;
    pub const color: usize = 0xc0;
    pub const color3: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const doublesided: usize = 0x19c;
    pub const gizmoreference: usize = 0xf0;
    pub const height: usize = 0x18c;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const shading: usize = 0x190;
    pub const sides: usize = 0x194;
    pub const size: usize = 0x198;
    pub const sizerelativeoffset: usize = 0x130;
    pub const transparency: usize = 0xcc;
    pub const visible: usize = 0xd0;
    pub const zindex: usize = 0x140;
}
pub mod queuemessage {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const id: usize = 0x98;
    pub const key: usize = 0xb0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const publishedat: usize = 0xc8;
    pub const sandboxed: usize = 0x94;
}
pub mod queueservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod qwidgetplugingui {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const closebuttonenabled: usize = 0x5a8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x260;
    pub const inputsinkenabled: usize = 0x258;
    pub const isnotoccluded: usize = 0x11d;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const plugin: usize = 0x488;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const resetonspawn: usize = 0x261;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const sandboxed: usize = 0x94;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const tabkeyboardnavigation: usize = 0x262;
    pub const title: usize = 0x560;
    pub const totalgroupscale: usize = 0x118;
    pub const zindexbehavior: usize = 0x25c;
}
pub mod ray {
    pub const direction: usize = 0xc;
    pub const origin: usize = 0x0;
}
pub mod raycast_params {
    pub const bruteforceallslow: usize = 0x11;
    pub const collisiongroup: usize = 0x28;
    pub const filterdescendantsinstances: usize = 0x18;
    pub const filtertype: usize = 0x14;
    pub const ignorewater: usize = 0x10;
    pub const margin: usize = 0x8;
    pub const respectcancollide: usize = 0x12;
    pub const sizegradient: usize = 0xc;
}
pub mod raycast_result {
    pub const distance: usize = 0x24;
    pub const instance: usize = 0x28;
    pub const material: usize = 0x20;
    pub const normal: usize = 0xc;
    pub const position: usize = 0x0;
}
pub mod rayvalue {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const value: usize = 0xb0;
}
pub mod rbxanalyticsservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod realtimemedia {
    pub const archivable: usize = 0x94;
    pub const audioinputactive: usize = 0x130;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const forwardinput: usize = 0x131;
    pub const isconnected: usize = 0x132;
    pub const isconnectionweak: usize = 0x133;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod recommendationpages {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isfinished: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod recommendationservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod rect {
    pub const max: usize = 0x8;
    pub const min: usize = 0x0;
}
pub mod reflectionservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod relativegui {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const active: usize = 0x340;
    pub const anchorpoint: usize = 0x2f0;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const automaticsize: usize = 0x2f8;
    pub const backgroundcolor3: usize = 0x2d8;
    pub const backgroundtransparency: usize = 0x2fc;
    pub const bordercolor: usize = 0x2e4;
    pub const bordercolor3: usize = 0x2e4;
    pub const bordermode: usize = 0x300;
    pub const bordersizepixel: usize = 0x304;
    pub const clipsdescendants: usize = 0x341;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const dragbeginconnectioncount: usize = 0x308;
    pub const draggable: usize = 0x342;
    pub const dragstoppedconnectioncount: usize = 0x30c;
    pub const guistate: usize = 0x310;
    pub const inputsink: usize = 0x334;
    pub const interactable: usize = 0x343;
    pub const isnotoccluded: usize = 0x11d;
    pub const layoutorder: usize = 0x314;
    pub const mouseenterconnectioncount: usize = 0x318;
    pub const mouseleaveconnectioncount: usize = 0x31c;
    pub const mousemovedconnectioncount: usize = 0x320;
    pub const mousewheelbackwardconnectioncount: usize = 0x324;
    pub const mousewheelforwardconnectioncount: usize = 0x328;
    pub const name: usize = 0x68;
    pub const nextselectiondown: usize = 0x258;
    pub const nextselectionleft: usize = 0x268;
    pub const nextselectionright: usize = 0x278;
    pub const nextselectionup: usize = 0x288;
    pub const parent: usize = 0x60;
    pub const position: usize = 0x2a8;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const rotation: usize = 0x32c;
    pub const sandboxed: usize = 0x94;
    pub const selectable: usize = 0x344;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const selectionimageobject: usize = 0x298;
    pub const selectionorder: usize = 0x330;
    pub const selectionrect2d: usize = 0x2b8;
    pub const sink: usize = 0x334;
    pub const size: usize = 0x2c8;
    pub const sizeconstraint: usize = 0x338;
    pub const totalgroupscale: usize = 0x118;
    pub const visible: usize = 0x345;
    pub const zindex: usize = 0x33c;
}
pub mod remotedebuggerserver {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod remoteevent {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod remotefunction {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod renderingtest {
    pub const archivable: usize = 0x94;
    pub const cframe: usize = 0xd8;
    pub const comparisondiffthreshold: usize = 0x1c0;
    pub const comparisonmethod: usize = 0x1c8;
    pub const comparisonpsnrthreshold: usize = 0x1c4;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const description: usize = 0xa0;
    pub const fieldofview: usize = 0x108;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const perftest: usize = 0x114;
    pub const position: usize = 0xfc;
    pub const predictionmode: usize = 0x97;
    pub const qualityauto: usize = 0x1b8;
    pub const qualitylevel: usize = 0x1bc;
    pub const renderingtestframecount: usize = 0x10c;
    pub const sandboxed: usize = 0x94;
    pub const shouldskip: usize = 0x115;
    pub const ticket: usize = 0xb8;
    pub const timeout: usize = 0x110;
}
pub mod rendersettings {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod renderview {
    pub const lightingvalid: usize = 0x279;
    pub const skyboxvalid: usize = 0x278;
}
pub mod replicatedfirst {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod replicatedstorage {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod requestorchestratorservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod reverbsoundeffect {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const decaytime: usize = 0xe0;
    pub const definescapabilities: usize = 0x94;
    pub const density: usize = 0xe4;
    pub const diffusion: usize = 0xe8;
    pub const drylevel: usize = 0xec;
    pub const enabled: usize = 0xa4;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const priority: usize = 0xa0;
    pub const sandboxed: usize = 0x94;
    pub const wetlevel: usize = 0xf0;
}
pub mod rigidconstraint {
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0xf8;
    pub const attachment1: usize = 0x118;
    pub const color: usize = 0xd8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa1;
    pub const enableskinning: usize = 0x150;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const visible: usize = 0xdc;
}
pub mod robloxpluginguiservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod robloxreplicatedstorage {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod robloxserializableinstance {
    pub const archivable: usize = 0x94;
    pub const data: usize = 0xa8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod robloxserverstorage {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod rocketpropulsion {
    pub const active: usize = 0x2c0;
    pub const archivable: usize = 0x94;
    pub const cartoonfactor: usize = 0x2a0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const maxspeed: usize = 0x2a4;
    pub const maxthrust: usize = 0x2a8;
    pub const maxtorque: usize = 0x288;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const target: usize = 0x278;
    pub const targetoffset: usize = 0x294;
    pub const targetradius: usize = 0x2ac;
    pub const thrustd: usize = 0x2b0;
    pub const thrustp: usize = 0x2b4;
    pub const turnd: usize = 0x2b8;
    pub const turnp: usize = 0x2bc;
}
pub mod rodconstraint {
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0xf8;
    pub const attachment1: usize = 0x118;
    pub const color: usize = 0xd8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa1;
    pub const length: usize = 0x158;
    pub const limitangle0: usize = 0x15c;
    pub const limitangle1: usize = 0x160;
    pub const limitsenabled: usize = 0x168;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const thickness: usize = 0x164;
    pub const visible: usize = 0xdc;
}
pub mod rolloutvalidation {
    pub const additionalfluffone: usize = 0x188;
    pub const additionalfluffthree: usize = 0x18c;
    pub const additionalflufftwo: usize = 0x318;
    pub const archivable: usize = 0x94;
    pub const creationversion: usize = 0x190;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const firstbinarystring: usize = 0xb0;
    pub const firstsharedexpectedvalue: usize = 0xc8;
    pub const firstsharedstring: usize = 0x170;
    pub const generationstrategy: usize = 0x194;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const secondbinaryexpectedvalue: usize = 0xe0;
    pub const secondbinarystring: usize = 0xf8;
    pub const secondsharedexpectedvalue: usize = 0x110;
    pub const secondsharedstring: usize = 0x178;
    pub const thirdbinaryexpectedvalue: usize = 0x128;
    pub const thirdbinarystring: usize = 0x140;
    pub const thirdsharedexpectedvalue: usize = 0x158;
    pub const thirdsharedstring: usize = 0x180;
}
pub mod rolloutvalidationservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod romarkrbxanalyticsservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod romarkservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod ropeconstraint {
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0xf8;
    pub const attachment1: usize = 0x118;
    pub const color: usize = 0xd8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa1;
    pub const length: usize = 0x158;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const restitution: usize = 0x15c;
    pub const sandboxed: usize = 0x94;
    pub const thickness: usize = 0x160;
    pub const visible: usize = 0xdc;
    pub const winchenabled: usize = 0x174;
    pub const winchforce: usize = 0x164;
    pub const winchresponsiveness: usize = 0x168;
    pub const winchspeed: usize = 0x16c;
    pub const winchtarget: usize = 0x170;
}
pub mod rotate {
    pub const active: usize = 0x130;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod rotatep {
    pub const active: usize = 0x130;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod rotatev {
    pub const active: usize = 0x130;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod rotationcurve {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod rtanimationtracker {
    pub const active: usize = 0x11c;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enablefallbackaudioinput: usize = 0x11d;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const sessionname: usize = 0xf0;
    pub const trackertype: usize = 0x118;
}
pub mod rtmessagingservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod runningaverageitemdouble {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod runningaverageitemint {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod runningaveragetimeintervalitem {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod runservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const runstate: usize = 0xc0;
    pub const sandboxed: usize = 0x94;
}
pub mod runtimecontentservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod runtimescriptservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod safetyservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const iscapturemodeforreport: usize = 0xa1;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod sceneanalysisservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod scenesnapshot {
}
pub mod screengui {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const cliptodevicesafearea: usize = 0x494;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const displayorder: usize = 0x488;
    pub const enabled: usize = 0x260;
    pub const ignoreguiinset: usize = 0x490;
    pub const ignorestitlebarreservation: usize = 0x495;
    pub const inputsinkenabled: usize = 0x258;
    pub const isnotoccluded: usize = 0x11d;
    pub const name: usize = 0x68;
    pub const ontopofcoreblur: usize = 0x496;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const resetonspawn: usize = 0x261;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const safeareacompatibility: usize = 0x48c;
    pub const sandboxed: usize = 0x94;
    pub const screeninsets: usize = 0x490;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const tabkeyboardnavigation: usize = 0x262;
    pub const totalgroupscale: usize = 0x118;
    pub const zindexbehavior: usize = 0x25c;
}
pub mod screenshotcapture {
    pub const capturetime: usize = 0x78;
    pub const capturetype: usize = 0x70;
}
pub mod screenshothud {
    pub const archivable: usize = 0x94;
    pub const camerabuttonposition: usize = 0xc0;
    pub const closebuttonposition: usize = 0xd0;
    pub const closewhenscreenshottaken: usize = 0xe4;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const experiencenameoverlayenabled: usize = 0xe5;
    pub const hidecoreguiforcaptures: usize = 0xe6;
    pub const hideplayerguiforcaptures: usize = 0xe7;
    pub const name: usize = 0x68;
    pub const overlayfont: usize = 0xe0;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const usernameoverlayenabled: usize = 0xe8;
    pub const visible: usize = 0xe9;
}
pub mod script {
    pub const archivable: usize = 0x94;
    pub const cachedremotesource: usize = 0xa0;
    pub const cachedremotesourceloadstate: usize = 0xd0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const disabled: usize = 0x10c;
    pub const enabled: usize = 0x10c;
    pub const hasassociateddrafts: usize = 0xd4;
    pub const isdifferentfromfilesystem: usize = 0xd5;
    pub const isplayerscript: usize = 0xd6;
    pub const linkedsource: usize = 0xe8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const runcontext: usize = 0x108;
    pub const sandboxed: usize = 0x94;
    pub const sandboxedsource: usize = 0xd8;
    pub const scriptguid: usize = 0xb8;
    pub const source: usize = 0x160;
}
pub mod scriptbuilder {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod scriptcontext {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const scriptsdisabled: usize = 0xa1;
}
pub mod scriptdebugger {
    pub const archivable: usize = 0x94;
    pub const currentline: usize = 0xb0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isdebugging: usize = 0x1d0;
    pub const ispaused: usize = 0x190;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const script: usize = 0xa0;
}
pub mod scriptdebuggerservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod scriptprofilerservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod scriptregistrationservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod scriptruntime {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod scriptservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod scrollingframe {
    pub const absolutecanvassize: usize = 0x71c;
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const absolutewindowsize: usize = 0x9e4;
    pub const active: usize = 0x340;
    pub const anchorpoint: usize = 0x2f0;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const automaticcanvassize: usize = 0x73c;
    pub const automaticsize: usize = 0x2f8;
    pub const backgroundcolor3: usize = 0x2d8;
    pub const backgroundtransparency: usize = 0x2fc;
    pub const bordercolor: usize = 0x2e4;
    pub const bordercolor3: usize = 0x2e4;
    pub const bordermode: usize = 0x300;
    pub const bordersizepixel: usize = 0x304;
    pub const canvasposition: usize = 0x724;
    pub const canvassize: usize = 0x6e0;
    pub const clipsdescendants: usize = 0x341;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const dragbeginconnectioncount: usize = 0x308;
    pub const draggable: usize = 0x342;
    pub const draggingscrollbar: usize = 0x740;
    pub const dragstoppedconnectioncount: usize = 0x30c;
    pub const elasticbehavior: usize = 0x744;
    pub const guistate: usize = 0x310;
    pub const horizontalbarrect: usize = 0x6f0;
    pub const horizontalscrollbarinset: usize = 0x748;
    pub const inputsink: usize = 0x334;
    pub const interactable: usize = 0x343;
    pub const isnotoccluded: usize = 0x11d;
    pub const layoutorder: usize = 0x314;
    pub const maxcanvasposition: usize = 0x72c;
    pub const mouseenterconnectioncount: usize = 0x318;
    pub const mouseleaveconnectioncount: usize = 0x31c;
    pub const mousemovedconnectioncount: usize = 0x320;
    pub const mousewheelbackwardconnectioncount: usize = 0x324;
    pub const mousewheelforwardconnectioncount: usize = 0x328;
    pub const name: usize = 0x68;
    pub const nextselectiondown: usize = 0x258;
    pub const nextselectionleft: usize = 0x268;
    pub const nextselectionright: usize = 0x278;
    pub const nextselectionup: usize = 0x288;
    pub const parent: usize = 0x60;
    pub const position: usize = 0x2a8;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const rotation: usize = 0x32c;
    pub const sandboxed: usize = 0x94;
    pub const scrollbarimagecolor3: usize = 0x710;
    pub const scrollbarimagetransparency: usize = 0x74c;
    pub const scrollbarthickness: usize = 0x750;
    pub const scrollingdirection: usize = 0x758;
    pub const scrollingenabled: usize = 0x764;
    pub const scrollrate: usize = 0x754;
    pub const scrollvelocity: usize = 0x734;
    pub const selectable: usize = 0x344;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const selectionimageobject: usize = 0x298;
    pub const selectionorder: usize = 0x330;
    pub const selectionrect2d: usize = 0x2b8;
    pub const sink: usize = 0x334;
    pub const size: usize = 0x2c8;
    pub const sizeconstraint: usize = 0x338;
    pub const smoothscroll: usize = 0x765;
    pub const totalgroupscale: usize = 0x118;
    pub const verticalbarrect: usize = 0x700;
    pub const verticalscrollbarinset: usize = 0x75c;
    pub const verticalscrollbarposition: usize = 0x760;
    pub const visible: usize = 0x345;
    pub const zindex: usize = 0x33c;
}
pub mod seat {
    pub const archivable: usize = 0x94;
    pub const audiocancollide: usize = 0x117;
    pub const backparama: usize = 0xa8;
    pub const backparamb: usize = 0xac;
    pub const backsurface: usize = 0xb0;
    pub const backsurfaceinput: usize = 0xb4;
    pub const bottomparama: usize = 0xb8;
    pub const bottomparamb: usize = 0xbc;
    pub const bottomsurface: usize = 0xc0;
    pub const bottomsurfaceinput: usize = 0xc4;
    pub const brickcolor: usize = 0x114;
    pub const castshadow: usize = 0x118;
    pub const color: usize = 0x114;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const disabled: usize = 0x208;
    pub const formfactor: usize = 0x1a8;
    pub const formfactorraw: usize = 0x1a8;
    pub const frontparama: usize = 0xc8;
    pub const frontparamb: usize = 0xcc;
    pub const frontsurface: usize = 0xd0;
    pub const frontsurfaceinput: usize = 0xd4;
    pub const leftparama: usize = 0xd8;
    pub const leftparamb: usize = 0xdc;
    pub const leftsurface: usize = 0xe0;
    pub const leftsurfaceinput: usize = 0xe4;
    pub const localtransparencymodifier: usize = 0xe8;
    pub const locked: usize = 0x119;
    pub const massless: usize = 0x11a;
    pub const name: usize = 0x68;
    pub const occupant: usize = 0x1e8;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const reflectance: usize = 0xec;
    pub const rightparama: usize = 0xf0;
    pub const rightparamb: usize = 0xf4;
    pub const rightsurface: usize = 0xf8;
    pub const rightsurfaceinput: usize = 0xfc;
    pub const sandboxed: usize = 0x94;
    pub const shape: usize = 0x1a9;
    pub const topparama: usize = 0x100;
    pub const topparamb: usize = 0x104;
    pub const topsurface: usize = 0x108;
    pub const topsurfaceinput: usize = 0x10c;
    pub const transparency: usize = 0x110;
}
pub mod selection {
    pub const activeinstance: usize = 0xc8;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const rendermode: usize = 0xb0;
    pub const sandboxed: usize = 0x94;
    pub const showactiveinstancehighlight: usize = 0xb4;
}
pub mod selectionbox {
    pub const adornee: usize = 0xd8;
    pub const archivable: usize = 0x94;
    pub const color: usize = 0xc0;
    pub const color3: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const linethickness: usize = 0xfc;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const studioselectionbox: usize = 0x104;
    pub const surfacecolor: usize = 0xf0;
    pub const surfacecolor3: usize = 0xf0;
    pub const surfacetransparency: usize = 0x100;
    pub const transparency: usize = 0xcc;
    pub const visible: usize = 0xd0;
}
pub mod selectionlasso {
    pub const archivable: usize = 0x94;
    pub const color: usize = 0xc0;
    pub const color3: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const humanoid: usize = 0xe0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const transparency: usize = 0xcc;
    pub const visible: usize = 0xd0;
}
pub mod selectionpartlasso {
    pub const archivable: usize = 0x94;
    pub const color: usize = 0xc0;
    pub const color3: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const humanoid: usize = 0xe0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const part: usize = 0xf8;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const transparency: usize = 0xcc;
    pub const visible: usize = 0xd0;
}
pub mod selectionpointlasso {
    pub const archivable: usize = 0x94;
    pub const color: usize = 0xc0;
    pub const color3: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const humanoid: usize = 0xe0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const point: usize = 0xf0;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const transparency: usize = 0xcc;
    pub const visible: usize = 0xd0;
}
pub mod selectionsphere {
    pub const adornee: usize = 0xd8;
    pub const archivable: usize = 0x94;
    pub const color: usize = 0xc0;
    pub const color3: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const surfacecolor: usize = 0xf0;
    pub const surfacecolor3: usize = 0xf0;
    pub const surfacetransparency: usize = 0xfc;
    pub const transparency: usize = 0xcc;
    pub const visible: usize = 0xd0;
}
pub mod selfviewconfiguration {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x98;
    pub const name: usize = 0x68;
    pub const open: usize = 0x99;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod sensorbase {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const updatetype: usize = 0x98;
}
pub mod serializationservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod serverreplicator {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod serverscriptservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const loadstringenabled: usize = 0xb0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod serverstorage {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod serviceprovider {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod sessioncheckservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod sessionservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod sharedtableregistry {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod shirt {
    pub const archivable: usize = 0x94;
    pub const color3: usize = 0xf8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const outfit1: usize = 0xa8;
    pub const outfit1content: usize = 0xa8;
    pub const outfit2: usize = 0xd0;
    pub const outfit2content: usize = 0xd0;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const shirttemplate: usize = 0xd0;
    pub const shirttemplatecontent: usize = 0xd0;
}
pub mod shirtgraphic {
    pub const archivable: usize = 0x94;
    pub const color3: usize = 0xd0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const graphic: usize = 0xa8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const texturecontent: usize = 0xa8;
}
pub mod skateboardcontroller {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const steer: usize = 0xe8;
    pub const throttle: usize = 0xec;
}
pub mod skateboardplatform {
    pub const archivable: usize = 0x94;
    pub const audiocancollide: usize = 0x117;
    pub const backparama: usize = 0xa8;
    pub const backparamb: usize = 0xac;
    pub const backsurface: usize = 0xb0;
    pub const backsurfaceinput: usize = 0xb4;
    pub const bottomparama: usize = 0xb8;
    pub const bottomparamb: usize = 0xbc;
    pub const bottomsurface: usize = 0xc0;
    pub const bottomsurfaceinput: usize = 0xc4;
    pub const brickcolor: usize = 0x114;
    pub const castshadow: usize = 0x118;
    pub const color: usize = 0x114;
    pub const controller: usize = 0x1d8;
    pub const controllinghumanoid: usize = 0x1e8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const formfactor: usize = 0x1a8;
    pub const formfactorraw: usize = 0x1a8;
    pub const frontparama: usize = 0xc8;
    pub const frontparamb: usize = 0xcc;
    pub const frontsurface: usize = 0xd0;
    pub const frontsurfaceinput: usize = 0xd4;
    pub const leftparama: usize = 0xd8;
    pub const leftparamb: usize = 0xdc;
    pub const leftsurface: usize = 0xe0;
    pub const leftsurfaceinput: usize = 0xe4;
    pub const localtransparencymodifier: usize = 0xe8;
    pub const locked: usize = 0x119;
    pub const massless: usize = 0x11a;
    pub const movestate: usize = 0x1f8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const reflectance: usize = 0xec;
    pub const rightparama: usize = 0xf0;
    pub const rightparamb: usize = 0xf4;
    pub const rightsurface: usize = 0xf8;
    pub const rightsurfaceinput: usize = 0xfc;
    pub const sandboxed: usize = 0x94;
    pub const shape: usize = 0x1a9;
    pub const steer: usize = 0x1fc;
    pub const stickywheels: usize = 0x204;
    pub const throttle: usize = 0x200;
    pub const topparama: usize = 0x100;
    pub const topparamb: usize = 0x104;
    pub const topsurface: usize = 0x108;
    pub const topsurfaceinput: usize = 0x10c;
    pub const transparency: usize = 0x110;
}
pub mod skin {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const skincolor: usize = 0xa8;
}
pub mod sky {
    pub const archivable: usize = 0x94;
    pub const celestialbodiesshown: usize = 0x1f8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const moonangularsize: usize = 0x1ec;
    pub const moontexturecontent: usize = 0xa0;
    pub const moontextureid: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const skyboxbackcontent: usize = 0xc8;
    pub const skyboxbk: usize = 0xc8;
    pub const skyboxdn: usize = 0xf0;
    pub const skyboxdowncontent: usize = 0xf0;
    pub const skyboxfrontcontent: usize = 0x118;
    pub const skyboxft: usize = 0x118;
    pub const skyboxleftcontent: usize = 0x140;
    pub const skyboxlf: usize = 0x140;
    pub const skyboxorientation: usize = 0x1e0;
    pub const skyboxrightcontent: usize = 0x168;
    pub const skyboxrt: usize = 0x168;
    pub const skyboxup: usize = 0x190;
    pub const skyboxupcontent: usize = 0x190;
    pub const starcount: usize = 0x1f0;
    pub const sunangularsize: usize = 0x1f4;
    pub const suntexturecontent: usize = 0x1b8;
    pub const suntextureid: usize = 0x1b8;
}
pub mod slidingballconstraint {
    pub const actuatortype: usize = 0x158;
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0xf8;
    pub const attachment1: usize = 0x118;
    pub const color: usize = 0xd8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa1;
    pub const limitsenabled: usize = 0x188;
    pub const linearresponsiveness: usize = 0x15c;
    pub const lowerlimit: usize = 0x160;
    pub const motormaxacceleration: usize = 0x164;
    pub const motormaxforce: usize = 0x168;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const restitution: usize = 0x16c;
    pub const sandboxed: usize = 0x94;
    pub const servomaxforce: usize = 0x170;
    pub const size: usize = 0x174;
    pub const softlockservouponreachingtarget: usize = 0x189;
    pub const speed: usize = 0x178;
    pub const targetposition: usize = 0x17c;
    pub const upperlimit: usize = 0x180;
    pub const velocity: usize = 0x184;
    pub const visible: usize = 0xdc;
}
pub mod slimanimationdataentity {
    pub const archivable: usize = 0x94;
    pub const boneparentindices: usize = 0xa8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const entityscale: usize = 0xd8;
    pub const entitysource: usize = 0xc8;
    pub const handle: usize = 0xe8;
    pub const isslimenabled: usize = 0xf4;
    pub const name: usize = 0x68;
    pub const numbones: usize = 0xec;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const rootindex: usize = 0xf0;
    pub const sandboxed: usize = 0x94;
    pub const sliminstancehashes: usize = 0xb0;
    pub const slimreplicationtimestampsec: usize = 0xe0;
}
pub mod slimanimationreplicationservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod slimcontentprovider {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod slimdebugsettings {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod slimreplicationservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod slimservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod smoke {
    pub const archivable: usize = 0x94;
    pub const color: usize = 0xa0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xc0;
    pub const localtransparencymodifier: usize = 0xac;
    pub const name: usize = 0x68;
    pub const opacity: usize = 0xb4;
    pub const opacity_xml: usize = 0xb4;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const risevelocity: usize = 0xb8;
    pub const risevelocity_xml: usize = 0xb8;
    pub const sandboxed: usize = 0x94;
    pub const size: usize = 0xbc;
    pub const size_xml: usize = 0xbc;
    pub const timescale: usize = 0xb0;
}
pub mod smoothvoxelsupgraderservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod snap {
    pub const active: usize = 0x130;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod socialservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod solidmodelcontentprovider {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod sound {
    pub const acousticsimulationenabled: usize = 0x10c;
    pub const archivable: usize = 0x94;
    pub const assetrepresentation: usize = 0xf0;
    pub const audiocontent: usize = 0xa0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const emittersize: usize = 0xfc;
    pub const ispaused: usize = 0x110;
    pub const isplaying: usize = 0x110;
    pub const looped: usize = 0x10d;
    pub const loopregion: usize = 0xe0;
    pub const maxdistance: usize = 0xf8;
    pub const mindistance: usize = 0xfc;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const pitch: usize = 0xf4;
    pub const playbackregion: usize = 0xe8;
    pub const playbackregionsenabled: usize = 0x10f;
    pub const playbackspeed: usize = 0xf4;
    pub const playing: usize = 0x110;
    pub const playingreplicator: usize = 0x110;
    pub const playonremove: usize = 0x10e;
    pub const predictionmode: usize = 0x97;
    pub const rolloffmaxdistance: usize = 0xf8;
    pub const rolloffmindistance: usize = 0xfc;
    pub const rolloffmode: usize = 0x100;
    pub const sandboxed: usize = 0x94;
    pub const soundgroup: usize = 0xc8;
    pub const soundid: usize = 0xa0;
    pub const timeposition: usize = 0xd8;
    pub const timepositionreplicator: usize = 0xd8;
    pub const usagecontextpermission: usize = 0x104;
    pub const volume: usize = 0x108;
    pub const xmlread_maxdistance_3: usize = 0xf8;
    pub const xmlread_mindistance_3: usize = 0xfc;
}
pub mod soundeffect {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa4;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const priority: usize = 0xa0;
    pub const sandboxed: usize = 0x94;
}
pub mod soundgroup {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const volume: usize = 0xa0;
}
pub mod soundservice {
    pub const acousticsimulationenabled: usize = 0x160;
    pub const ambientreverb: usize = 0x138;
    pub const archivable: usize = 0x94;
    pub const audioapibydefault: usize = 0x13c;
    pub const charactersoundsusenewapi: usize = 0x140;
    pub const datacost: usize = 0xb0;
    pub const defaultlistenerlocation: usize = 0x148;
    pub const definescapabilities: usize = 0x94;
    pub const diffractionenabled: usize = 0x161;
    pub const distancefactor: usize = 0x14c;
    pub const dopplerscale: usize = 0x150;
    pub const isnewexpforaudioapibydefault: usize = 0x162;
    pub const listenercframe: usize = 0x108;
    pub const listenerobject: usize = 0xd0;
    pub const listenertype: usize = 0x154;
    pub const name: usize = 0x68;
    pub const occlusionenabled: usize = 0x163;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const respectfilteringenabled: usize = 0x164;
    pub const reverbenabled: usize = 0x165;
    pub const rolloffscale: usize = 0x158;
    pub const sandboxed: usize = 0x94;
    pub const volumetricaudio: usize = 0x15c;
}
pub mod soundshimservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod sparkles {
    pub const archivable: usize = 0x94;
    pub const color: usize = 0xa0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xb4;
    pub const localtransparencymodifier: usize = 0xac;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const sparklecolor: usize = 0xa0;
    pub const timescale: usize = 0xb0;
}
pub mod spawnerservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod spawnlocation {
    pub const allowteamchangeontouch: usize = 0x1c0;
    pub const archivable: usize = 0x94;
    pub const audiocancollide: usize = 0x117;
    pub const backparama: usize = 0xa8;
    pub const backparamb: usize = 0xac;
    pub const backsurface: usize = 0xb0;
    pub const backsurfaceinput: usize = 0xb4;
    pub const bottomparama: usize = 0xb8;
    pub const bottomparamb: usize = 0xbc;
    pub const bottomsurface: usize = 0xc0;
    pub const bottomsurfaceinput: usize = 0xc4;
    pub const brickcolor: usize = 0x114;
    pub const castshadow: usize = 0x118;
    pub const color: usize = 0x114;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const duration: usize = 0x1b8;
    pub const enabled: usize = 0x1c1;
    pub const formfactor: usize = 0x1a8;
    pub const formfactorraw: usize = 0x1a8;
    pub const frontparama: usize = 0xc8;
    pub const frontparamb: usize = 0xcc;
    pub const frontsurface: usize = 0xd0;
    pub const frontsurfaceinput: usize = 0xd4;
    pub const leftparama: usize = 0xd8;
    pub const leftparamb: usize = 0xdc;
    pub const leftsurface: usize = 0xe0;
    pub const leftsurfaceinput: usize = 0xe4;
    pub const localtransparencymodifier: usize = 0xe8;
    pub const locked: usize = 0x119;
    pub const massless: usize = 0x11a;
    pub const name: usize = 0x68;
    pub const neutral: usize = 0x1c2;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const reflectance: usize = 0xec;
    pub const rightparama: usize = 0xf0;
    pub const rightparamb: usize = 0xf4;
    pub const rightsurface: usize = 0xf8;
    pub const rightsurfaceinput: usize = 0xfc;
    pub const sandboxed: usize = 0x94;
    pub const shape: usize = 0x1a9;
    pub const teamcolor: usize = 0x1bc;
    pub const topparama: usize = 0x100;
    pub const topparamb: usize = 0x104;
    pub const topsurface: usize = 0x108;
    pub const topsurfaceinput: usize = 0x10c;
    pub const transparency: usize = 0x110;
}
pub mod specialmesh {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const meshcontent: usize = 0xd0;
    pub const meshid: usize = 0xd0;
    pub const meshtype: usize = 0x120;
    pub const name: usize = 0x68;
    pub const offset: usize = 0xa0;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const scale: usize = 0xac;
    pub const texturecontent: usize = 0xf8;
    pub const textureid: usize = 0xf8;
    pub const vertexcolor: usize = 0xb8;
}
pub mod spherehandleadornment {
    pub const adorncullingmode: usize = 0x13c;
    pub const adornee: usize = 0xd8;
    pub const alwaysontop: usize = 0x144;
    pub const archivable: usize = 0x94;
    pub const cframe: usize = 0x100;
    pub const color: usize = 0xc0;
    pub const color3: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const doublesided: usize = 0x194;
    pub const gizmoreference: usize = 0xf0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const radius: usize = 0x18c;
    pub const sandboxed: usize = 0x94;
    pub const shading: usize = 0x190;
    pub const sizerelativeoffset: usize = 0x130;
    pub const transparency: usize = 0xcc;
    pub const visible: usize = 0xd0;
    pub const zindex: usize = 0x140;
}
pub mod spotlight {
    pub const angle: usize = 0xbc;
    pub const archivable: usize = 0x94;
    pub const brightness: usize = 0xb4;
    pub const color: usize = 0xa8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xb8;
    pub const face: usize = 0xc0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const range: usize = 0xc4;
    pub const sandboxed: usize = 0x94;
    pub const shadows: usize = 0xb9;
}
pub mod springconstraint {
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0xf8;
    pub const attachment1: usize = 0x118;
    pub const coils: usize = 0x158;
    pub const color: usize = 0xd8;
    pub const damping: usize = 0x15c;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa1;
    pub const freelength: usize = 0x160;
    pub const limitsenabled: usize = 0x17c;
    pub const maxforce: usize = 0x164;
    pub const maxlength: usize = 0x168;
    pub const minlength: usize = 0x16c;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const radius: usize = 0x170;
    pub const sandboxed: usize = 0x94;
    pub const stiffness: usize = 0x174;
    pub const thickness: usize = 0x178;
    pub const visible: usize = 0xdc;
}
pub mod standalonepluginscripts {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod standardpages {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isfinished: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod standardqueue {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod startercharacterscripts {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod startergear {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const loaded: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod startergui {
    pub const archivable: usize = 0x94;
    pub const clipsdescendantssupportsrotation: usize = 0x170;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const interactionmode: usize = 0x174;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const processuserinput: usize = 0x184;
    pub const resetplayerguionspawn: usize = 0x185;
    pub const rtltextsupport: usize = 0x178;
    pub const sandboxed: usize = 0x94;
    pub const screenorientation: usize = 0x17c;
    pub const showdevelopmentgui: usize = 0x186;
    pub const studiodefaultstylesheet: usize = 0x150;
    pub const studioinsertwidgetlayercollectorautolinkstylesheet: usize = 0x160;
    pub const virtualcursormode: usize = 0x180;
}
pub mod starterpack {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod starterplayer {
    pub const allowcustomanimations: usize = 0x118;
    pub const archivable: usize = 0x94;
    pub const autojumpenabled: usize = 0x119;
    pub const avatarjointupgrade: usize = 0xc0;
    pub const avatarjointupgrade_serializedrollout: usize = 0xc0;
    pub const cameramaxzoomdistance: usize = 0xc4;
    pub const cameraminzoomdistance: usize = 0xc8;
    pub const cameramode: usize = 0xcc;
    pub const characterbreakjointsondeath: usize = 0x11a;
    pub const characterjumpheight: usize = 0xd0;
    pub const characterjumppower: usize = 0xd4;
    pub const charactermaxslopeangle: usize = 0xd8;
    pub const characterusejumppower: usize = 0x11b;
    pub const characterwalkspeed: usize = 0xdc;
    pub const classicdeath: usize = 0x11c;
    pub const createdefaultplayermodule: usize = 0x11d;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const devcameraocclusionmode: usize = 0xe0;
    pub const devcomputercameramovementmode: usize = 0xe4;
    pub const devcomputermovementmode: usize = 0xe8;
    pub const devtouchcameramovementmode: usize = 0xec;
    pub const devtouchmovementmode: usize = 0xf0;
    pub const enabledynamicheads: usize = 0xf4;
    pub const enablemouselockoption: usize = 0x11e;
    pub const gamesettingsavatar: usize = 0xf8;
    pub const gamesettingsr15collision: usize = 0xfc;
    pub const healthdisplaydistance: usize = 0x100;
    pub const loadcharacterappearance: usize = 0x11f;
    pub const loadcharacterlayeredclothing: usize = 0x104;
    pub const luacharactercontroller: usize = 0x108;
    pub const name: usize = 0x68;
    pub const namedisplaydistance: usize = 0x10c;
    pub const parent: usize = 0x60;
    pub const placeavatarrules: usize = 0xb0;
    pub const playermodulestatus: usize = 0x110;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const useimprovedcharacterevents: usize = 0x114;
    pub const useremotesenabled: usize = 0x120;
}
pub mod starterplayerscripts {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod startupmessageservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod statemachinedefinition {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const nodeid: usize = 0x98;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod statemachinetransitiondefinition {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const from: usize = 0xb0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const priority: usize = 0xd0;
    pub const sandboxed: usize = 0x94;
    pub const to: usize = 0xc0;
    pub const transitionid: usize = 0x98;
}
pub mod stats {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const frametime: usize = 0x1e8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const rendercpuframetime: usize = 0x1ec;
    pub const rendergpuframetime: usize = 0x1f0;
    pub const sandboxed: usize = 0x94;
    pub const scenedrawcallcount: usize = 0x1f8;
    pub const scenetrianglecount: usize = 0x1f4;
    pub const shadowsdrawcallcount: usize = 0x210;
    pub const shadowstrianglecount: usize = 0x20c;
    pub const ui2ddrawcallcount: usize = 0x200;
    pub const ui2dtrianglecount: usize = 0x1fc;
    pub const ui3ddrawcallcount: usize = 0x208;
    pub const ui3dtrianglecount: usize = 0x204;
}
pub mod statsitem {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const value: usize = 0x98;
}
pub mod status {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const levelofdetail: usize = 0x134;
    pub const lodentity: usize = 0xa8;
    pub const modelmeshcframe: usize = 0xf8;
    pub const modelmeshdata: usize = 0xd8;
    pub const modelmeshsize: usize = 0x128;
    pub const modelstreamingmode: usize = 0x138;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const primarypart: usize = 0xb8;
    pub const sandboxed: usize = 0x94;
    pub const scale: usize = 0x13c;
    pub const scalefactor: usize = 0x13c;
    pub const slimanimationtarget: usize = 0xc8;
    pub const slimhash: usize = 0xe0;
    pub const slimnormalizationdata: usize = 0xe8;
    pub const worldpivotdata: usize = 0xf0;
}
pub mod stopwatchreporter {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod stringvalue {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const value: usize = 0xa0;
}
pub mod studiodata {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enablescriptcollabbydefaultonload: usize = 0xb0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod stylebase {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod stylederive {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const index: usize = 0xb0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const priority: usize = 0xb4;
    pub const sandboxed: usize = 0x94;
    pub const stylesheet: usize = 0xa0;
}
pub mod stylelink {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const stylesheet: usize = 0x98;
}
pub mod stylequery {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const isactive: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod stylerule {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const index: usize = 0x140;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const priority: usize = 0x144;
    pub const sandboxed: usize = 0x94;
    pub const selector: usize = 0x110;
    pub const selectorerror: usize = 0x128;
}
pub mod stylesheet {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod stylingservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod sunrayseffect {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x98;
    pub const intensity: usize = 0x9c;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const spread: usize = 0xa0;
}
pub mod surfaceappearance {
    pub const alphamode: usize = 0x1a8;
    pub const archivable: usize = 0x94;
    pub const color: usize = 0x190;
    pub const colormap: usize = 0xa0;
    pub const colormapcontent: usize = 0xa0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const emissivemaskcontent: usize = 0xc8;
    pub const emissivestrength: usize = 0x1ac;
    pub const emissivetint: usize = 0x19c;
    pub const metalnessmap: usize = 0xf0;
    pub const metalnessmapcontent: usize = 0xf0;
    pub const name: usize = 0x68;
    pub const normalmap: usize = 0x118;
    pub const normalmapcontent: usize = 0x118;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const resamplemode: usize = 0x1b0;
    pub const roughnessmap: usize = 0x140;
    pub const roughnessmapcontent: usize = 0x140;
    pub const sandboxed: usize = 0x94;
    pub const surfaceslot: usize = 0x1b4;
    pub const texturepack: usize = 0x168;
    pub const texturepackcontent: usize = 0x168;
}
pub mod surfacegui {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const active: usize = 0x49c;
    pub const adornee: usize = 0x488;
    pub const alwaysontop: usize = 0x5b4;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const brightness: usize = 0x590;
    pub const canvassize: usize = 0x588;
    pub const clipsdescendants: usize = 0x5b5;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x260;
    pub const face: usize = 0x498;
    pub const horizontalcurvature: usize = 0x594;
    pub const inputsinkenabled: usize = 0x258;
    pub const isnotoccluded: usize = 0x11d;
    pub const lightinfluence: usize = 0x598;
    pub const maxdistance: usize = 0x59c;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const pixelsperstud: usize = 0x5a0;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const resetonspawn: usize = 0x261;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const sandboxed: usize = 0x94;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const shape: usize = 0x5a4;
    pub const sizingmode: usize = 0x5a8;
    pub const tabkeyboardnavigation: usize = 0x262;
    pub const toolpunchthroughdistance: usize = 0x5ac;
    pub const totalgroupscale: usize = 0x118;
    pub const zindexbehavior: usize = 0x25c;
}
pub mod surfaceguibase {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const active: usize = 0x49c;
    pub const adornee: usize = 0x488;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x260;
    pub const face: usize = 0x498;
    pub const inputsinkenabled: usize = 0x258;
    pub const isnotoccluded: usize = 0x11d;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const resetonspawn: usize = 0x261;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const sandboxed: usize = 0x94;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const tabkeyboardnavigation: usize = 0x262;
    pub const totalgroupscale: usize = 0x118;
    pub const zindexbehavior: usize = 0x25c;
}
pub mod surfacelight {
    pub const angle: usize = 0xbc;
    pub const archivable: usize = 0x94;
    pub const brightness: usize = 0xb4;
    pub const color: usize = 0xa8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xb8;
    pub const face: usize = 0xc0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const range: usize = 0xc4;
    pub const sandboxed: usize = 0x94;
    pub const shadows: usize = 0xb9;
}
pub mod surfaceselection {
    pub const adornee: usize = 0xd8;
    pub const archivable: usize = 0x94;
    pub const color: usize = 0xc0;
    pub const color3: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const targetsurface: usize = 0xe8;
    pub const transparency: usize = 0xcc;
    pub const visible: usize = 0xd0;
}
pub mod swimcontroller {
    pub const accelerationtime: usize = 0xc0;
    pub const active: usize = 0xa4;
    pub const archivable: usize = 0x94;
    pub const balancerigidityenabled: usize = 0xa5;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const movespeedfactor: usize = 0xa0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const pitchmaxtorque: usize = 0xc4;
    pub const pitchspeedfactor: usize = 0xc8;
    pub const predictionmode: usize = 0x97;
    pub const rollmaxtorque: usize = 0xcc;
    pub const rollspeedfactor: usize = 0xd0;
    pub const sandboxed: usize = 0x94;
}
pub mod systemthemeservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod taskscheduler {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const jobname: usize = 0x18;
    pub const maxfps: usize = 0xb8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const pointer: usize = 0x7abf738;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod team {
    pub const archivable: usize = 0x94;
    pub const autoassignable: usize = 0xa4;
    pub const autocolorcharacters: usize = 0xa5;
    pub const childorder: usize = 0x98;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const score: usize = 0x9c;
    pub const teamcolor: usize = 0xa0;
}
pub mod teamcreatedata {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod teams {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod telemetryservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod teleportasyncresult {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const privateserverid: usize = 0x98;
    pub const reservedserveraccesscode: usize = 0xb0;
    pub const sandboxed: usize = 0x94;
}
pub mod teleportoptions {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const forcepublicserver: usize = 0xf8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const reservedserveraccesscode: usize = 0x98;
    pub const reservedserverid: usize = 0xb0;
    pub const sandboxed: usize = 0x94;
    pub const serverinstanceid: usize = 0xc8;
    pub const shouldreserveserver: usize = 0xf9;
    pub const vipserverid: usize = 0xe0;
}
pub mod teleportservice {
    pub const archivable: usize = 0x94;
    pub const customizedteleportui: usize = 0xb0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod temporarycagemeshprovider {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod terrain {
    pub const acquisitionmethod: usize = 0x1c4;
    pub const archivable: usize = 0x94;
    pub const audiocancollide: usize = 0x117;
    pub const backparama: usize = 0xa8;
    pub const backparamb: usize = 0xac;
    pub const backsurface: usize = 0xb0;
    pub const backsurfaceinput: usize = 0xb4;
    pub const bottomparama: usize = 0xb8;
    pub const bottomparamb: usize = 0xbc;
    pub const bottomsurface: usize = 0xc0;
    pub const bottomsurfaceinput: usize = 0xc4;
    pub const brickcolor: usize = 0x114;
    pub const castshadow: usize = 0x118;
    pub const color: usize = 0x114;
    pub const datacost: usize = 0xb0;
    pub const decoration: usize = 0x1e0;
    pub const definescapabilities: usize = 0x94;
    pub const expandedterrainresolved: usize = 0x1e1;
    pub const frontparama: usize = 0xc8;
    pub const frontparamb: usize = 0xcc;
    pub const frontsurface: usize = 0xd0;
    pub const frontsurfaceinput: usize = 0xd4;
    pub const grasslength: usize = 0x1c8;
    pub const lastusedmodificationmethod: usize = 0x1cc;
    pub const leftparama: usize = 0xd8;
    pub const leftparamb: usize = 0xdc;
    pub const leftsurface: usize = 0xe0;
    pub const leftsurfaceinput: usize = 0xe4;
    pub const localtransparencymodifier: usize = 0xe8;
    pub const locked: usize = 0x119;
    pub const massless: usize = 0x11a;
    pub const materialcolors: usize = 0x498;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const reflectance: usize = 0xec;
    pub const rightparama: usize = 0xf0;
    pub const rightparamb: usize = 0xf4;
    pub const rightsurface: usize = 0xf8;
    pub const rightsurfaceinput: usize = 0xfc;
    pub const sandboxed: usize = 0x94;
    pub const smoothvoxelsupgraded: usize = 0x1e2;
    pub const topparama: usize = 0x100;
    pub const topparamb: usize = 0x104;
    pub const topsurface: usize = 0x108;
    pub const topsurfaceinput: usize = 0x10c;
    pub const transparency: usize = 0x110;
    pub const watercolor: usize = 0x1b8;
    pub const waterreflectance: usize = 0x1d0;
    pub const watertransparency: usize = 0x1d4;
    pub const waterwavesize: usize = 0x1d8;
    pub const waterwavespeed: usize = 0x1dc;
}
pub mod terraindetail {
    pub const archivable: usize = 0x94;
    pub const colormapcontent: usize = 0xa0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const emissivemaskcontent: usize = 0xc8;
    pub const emissivestrength: usize = 0x19c;
    pub const emissivetint: usize = 0x190;
    pub const face: usize = 0x1a0;
    pub const materialpattern: usize = 0x1a4;
    pub const metalnessmapcontent: usize = 0xf0;
    pub const name: usize = 0x68;
    pub const normalmapcontent: usize = 0x118;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const roughnessmapcontent: usize = 0x140;
    pub const sandboxed: usize = 0x94;
    pub const studspertile: usize = 0x1a8;
    pub const texturepack: usize = 0x168;
    pub const texturepackcontent: usize = 0x168;
}
pub mod terrainiterateoperation {
}
pub mod terrainmodifyoperation {
}
pub mod terrainreadoperation {
}
pub mod terrainregion {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const extentsmax: usize = 0xa0;
    pub const extentsmin: usize = 0xa6;
    pub const issmooth: usize = 0xb0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod terrainwriteoperation {
}
pub mod testcase {
    pub const suitename: usize = 0x58;
    pub const testid: usize = 0x70;
    pub const testname: usize = 0x88;
    pub const timeoutsec: usize = 0xa0;
}
pub mod testcoordinatorservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod testexecutioncontext {
}
pub mod testfailure {
    pub const line: usize = 0xa0;
    pub const matcher: usize = 0x58;
    pub const message: usize = 0x70;
    pub const stacktrace: usize = 0x88;
}
pub mod testresult {
    pub const duration: usize = 0xd0;
    pub const failedchecks: usize = 0xd8;
    pub const passedchecks: usize = 0xdc;
    pub const skipreason: usize = 0x58;
    pub const status: usize = 0xe0;
    pub const suitename: usize = 0x70;
    pub const testid: usize = 0x88;
    pub const testname: usize = 0xa0;
    pub const uncaughterror: usize = 0xb8;
}
pub mod testrunresult {
    pub const duration: usize = 0x70;
    pub const failed: usize = 0x78;
    pub const passed: usize = 0x7c;
    pub const skipped: usize = 0x80;
    pub const status: usize = 0x84;
    pub const summary: usize = 0x58;
    pub const total: usize = 0x88;
}
pub mod testservice {
    pub const archivable: usize = 0x94;
    pub const autoruns: usize = 0xe8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const description: usize = 0xa8;
    pub const errorcount: usize = 0xd8;
    pub const executewithstudiorun: usize = 0xe9;
    pub const is30fpsthrottleenabled: usize = 0xec;
    pub const isphysicsenvironmentalthrottled: usize = 0xea;
    pub const issleepallowed: usize = 0xeb;
    pub const name: usize = 0x68;
    pub const numberofplayers: usize = 0xdc;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const simulatesecondslag: usize = 0xc8;
    pub const testcount: usize = 0xe0;
    pub const throttlephysicstorealtime: usize = 0xec;
    pub const timeout: usize = 0xd0;
    pub const warncount: usize = 0xe4;
}
pub mod testsuite {
    pub const suitename: usize = 0x58;
    pub const timeoutsec: usize = 0x70;
}
pub mod textbox {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const active: usize = 0x340;
    pub const anchorpoint: usize = 0x2f0;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const automaticsize: usize = 0x2f8;
    pub const backgroundcolor3: usize = 0x2d8;
    pub const backgroundtransparency: usize = 0x2fc;
    pub const bordercolor: usize = 0x2e4;
    pub const bordercolor3: usize = 0x2e4;
    pub const bordermode: usize = 0x300;
    pub const bordersizepixel: usize = 0x304;
    pub const cleartextonfocus: usize = 0xb08;
    pub const clipsdescendants: usize = 0x341;
    pub const confidential: usize = 0xb09;
    pub const contenttext: usize = 0xa10;
    pub const cursorposition: usize = 0xad4;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const dragbeginconnectioncount: usize = 0x308;
    pub const draggable: usize = 0x342;
    pub const dragstoppedconnectioncount: usize = 0x30c;
    pub const fontface: usize = 0xaa0;
    pub const guistate: usize = 0x310;
    pub const hasfocus: usize = 0xb0a;
    pub const inputsink: usize = 0x334;
    pub const interactable: usize = 0x343;
    pub const isnotoccluded: usize = 0x11d;
    pub const layoutorder: usize = 0x314;
    pub const lineheight: usize = 0xad8;
    pub const localizationmatchedsourcetext: usize = 0xa40;
    pub const localizationmatchidentifier: usize = 0xa28;
    pub const localizedplaceholdertext: usize = 0xa58;
    pub const manualfocusrelease: usize = 0xb0b;
    pub const maxvisiblegraphemes: usize = 0xadc;
    pub const mouseenterconnectioncount: usize = 0x318;
    pub const mouseleaveconnectioncount: usize = 0x31c;
    pub const mousemovedconnectioncount: usize = 0x320;
    pub const mousewheelbackwardconnectioncount: usize = 0x324;
    pub const mousewheelforwardconnectioncount: usize = 0x328;
    pub const multiline: usize = 0xb0c;
    pub const name: usize = 0x68;
    pub const nextselectiondown: usize = 0x258;
    pub const nextselectionleft: usize = 0x268;
    pub const nextselectionright: usize = 0x278;
    pub const nextselectionup: usize = 0x288;
    pub const opentypefeatures: usize = 0xaa8;
    pub const overlaynativeinput: usize = 0xb0d;
    pub const parent: usize = 0x60;
    pub const placeholdercolor3: usize = 0xab0;
    pub const placeholdertext: usize = 0xa78;
    pub const position: usize = 0x2a8;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const returnkeytype: usize = 0xae0;
    pub const richtext: usize = 0xb0e;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const rotation: usize = 0x32c;
    pub const sandboxed: usize = 0x94;
    pub const selectable: usize = 0x344;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const selectionimageobject: usize = 0x298;
    pub const selectionorder: usize = 0x330;
    pub const selectionrect2d: usize = 0x2b8;
    pub const selectionstart: usize = 0xae4;
    pub const shouldemitreturnevents: usize = 0xb0f;
    pub const shouldemittabevents: usize = 0xb10;
    pub const shouldemitupanddownarrowevents: usize = 0xb11;
    pub const shownativeinput: usize = 0xb12;
    pub const sink: usize = 0x334;
    pub const size: usize = 0x2c8;
    pub const sizeconstraint: usize = 0x338;
    pub const text: usize = 0xa90;
    pub const textcolor3: usize = 0xabc;
    pub const textdirection: usize = 0xae8;
    pub const texteditable: usize = 0xb13;
    pub const textfits: usize = 0xb14;
    pub const textinputtype: usize = 0xaec;
    pub const textscaled: usize = 0xb15;
    pub const textsize: usize = 0xaf0;
    pub const textstrokecolor3: usize = 0xac8;
    pub const textstroketransparency: usize = 0xaf4;
    pub const texttransparency: usize = 0xaf8;
    pub const texttruncate: usize = 0xafc;
    pub const textwrapped: usize = 0xb16;
    pub const textxalignment: usize = 0xb00;
    pub const textyalignment: usize = 0xb04;
    pub const totalgroupscale: usize = 0x118;
    pub const visible: usize = 0x345;
    pub const zindex: usize = 0x33c;
}
pub mod textboxservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod textbutton {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const active: usize = 0x340;
    pub const anchorpoint: usize = 0x2f0;
    pub const archivable: usize = 0x94;
    pub const autobuttoncolor: usize = 0x6ac;
    pub const autolocalize: usize = 0x11c;
    pub const automaticsize: usize = 0x2f8;
    pub const backgroundcolor3: usize = 0x2d8;
    pub const backgroundtransparency: usize = 0x2fc;
    pub const bordercolor: usize = 0x2e4;
    pub const bordercolor3: usize = 0x2e4;
    pub const bordermode: usize = 0x300;
    pub const bordersizepixel: usize = 0x304;
    pub const clipsdescendants: usize = 0x341;
    pub const confidential: usize = 0xd5c;
    pub const contenttext: usize = 0xc98;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const dragbeginconnectioncount: usize = 0x308;
    pub const draggable: usize = 0x342;
    pub const dragstoppedconnectioncount: usize = 0x30c;
    pub const fontface: usize = 0xd10;
    pub const guistate: usize = 0x310;
    pub const hoverhapticeffect: usize = 0x668;
    pub const inputsink: usize = 0x334;
    pub const interactable: usize = 0x343;
    pub const isnotoccluded: usize = 0x11d;
    pub const layoutorder: usize = 0x314;
    pub const lineheight: usize = 0xd38;
    pub const localizationmatchedsourcetext: usize = 0xcc8;
    pub const localizationmatchidentifier: usize = 0xcb0;
    pub const localizedtext: usize = 0xce0;
    pub const maxvisiblegraphemes: usize = 0xd3c;
    pub const modal: usize = 0x6ad;
    pub const mousebutton1clickconnectioncount: usize = 0x690;
    pub const mousebutton1downconnectioncount: usize = 0x694;
    pub const mousebutton1upconnectioncount: usize = 0x698;
    pub const mousebutton2clickconnectioncount: usize = 0x69c;
    pub const mousebutton2downconnectioncount: usize = 0x6a0;
    pub const mousebutton2upconnectioncount: usize = 0x6a4;
    pub const mouseenterconnectioncount: usize = 0x318;
    pub const mouseleaveconnectioncount: usize = 0x31c;
    pub const mousemovedconnectioncount: usize = 0x320;
    pub const mousewheelbackwardconnectioncount: usize = 0x324;
    pub const mousewheelforwardconnectioncount: usize = 0x328;
    pub const name: usize = 0x68;
    pub const nextselectiondown: usize = 0x258;
    pub const nextselectionleft: usize = 0x268;
    pub const nextselectionright: usize = 0x278;
    pub const nextselectionup: usize = 0x288;
    pub const opentypefeatures: usize = 0xd18;
    pub const parent: usize = 0x60;
    pub const position: usize = 0x2a8;
    pub const predictionmode: usize = 0x97;
    pub const presshapticeffect: usize = 0x678;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const richtext: usize = 0xd5d;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const rotation: usize = 0x32c;
    pub const sandboxed: usize = 0x94;
    pub const selectable: usize = 0x344;
    pub const selected: usize = 0x6ae;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const selectionimageobject: usize = 0x298;
    pub const selectionorder: usize = 0x330;
    pub const selectionrect2d: usize = 0x2b8;
    pub const sink: usize = 0x334;
    pub const size: usize = 0x2c8;
    pub const sizeconstraint: usize = 0x338;
    pub const style: usize = 0x6a8;
    pub const text: usize = 0xd00;
    pub const textcolor3: usize = 0xd20;
    pub const textdirection: usize = 0xd40;
    pub const textfits: usize = 0xd5e;
    pub const textscaled: usize = 0xd5f;
    pub const textsize: usize = 0xd44;
    pub const textstrokecolor3: usize = 0xd2c;
    pub const textstroketransparency: usize = 0xd48;
    pub const texttransparency: usize = 0xd4c;
    pub const texttruncate: usize = 0xd50;
    pub const textwrapped: usize = 0xd60;
    pub const textxalignment: usize = 0xd54;
    pub const textyalignment: usize = 0xd58;
    pub const totalgroupscale: usize = 0x118;
    pub const visible: usize = 0x345;
    pub const zindex: usize = 0x33c;
}
pub mod textchannel {
    pub const addplayersonjoin: usize = 0xa8;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const directchatrequester: usize = 0x98;
    pub const isdefaulttextchannel: usize = 0xa9;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod textchannelwindow {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const active: usize = 0x340;
    pub const anchorpoint: usize = 0x2f0;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const automaticsize: usize = 0x2f8;
    pub const backgroundcolor3: usize = 0x2d8;
    pub const backgroundtransparency: usize = 0x2fc;
    pub const bordercolor: usize = 0x2e4;
    pub const bordercolor3: usize = 0x2e4;
    pub const bordermode: usize = 0x300;
    pub const bordersizepixel: usize = 0x304;
    pub const clipsdescendants: usize = 0x341;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const dragbeginconnectioncount: usize = 0x308;
    pub const draggable: usize = 0x342;
    pub const dragstoppedconnectioncount: usize = 0x30c;
    pub const fontface: usize = 0x670;
    pub const guistate: usize = 0x310;
    pub const inputsink: usize = 0x334;
    pub const interactable: usize = 0x343;
    pub const isnotoccluded: usize = 0x11d;
    pub const isrendering: usize = 0x678;
    pub const layoutorder: usize = 0x314;
    pub const mouseenterconnectioncount: usize = 0x318;
    pub const mouseleaveconnectioncount: usize = 0x31c;
    pub const mousemovedconnectioncount: usize = 0x320;
    pub const mousewheelbackwardconnectioncount: usize = 0x324;
    pub const mousewheelforwardconnectioncount: usize = 0x328;
    pub const name: usize = 0x68;
    pub const nextselectiondown: usize = 0x258;
    pub const nextselectionleft: usize = 0x268;
    pub const nextselectionright: usize = 0x278;
    pub const nextselectionup: usize = 0x288;
    pub const parent: usize = 0x60;
    pub const position: usize = 0x2a8;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const rotation: usize = 0x32c;
    pub const sandboxed: usize = 0x94;
    pub const selectable: usize = 0x344;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const selectionimageobject: usize = 0x298;
    pub const selectionorder: usize = 0x330;
    pub const selectionrect2d: usize = 0x2b8;
    pub const showavatars: usize = 0x679;
    pub const sink: usize = 0x334;
    pub const size: usize = 0x2c8;
    pub const sizeconstraint: usize = 0x338;
    pub const target: usize = 0x660;
    pub const totalgroupscale: usize = 0x118;
    pub const usedefaultfont: usize = 0x67a;
    pub const visible: usize = 0x345;
    pub const zindex: usize = 0x33c;
}
pub mod textchatcommand {
    pub const archivable: usize = 0x94;
    pub const autocompletevisible: usize = 0xcc;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const delivermessage: usize = 0xcd;
    pub const enabled: usize = 0xce;
    pub const matchmode: usize = 0xc8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const primaryalias: usize = 0x98;
    pub const sandboxed: usize = 0x94;
    pub const secondaryalias: usize = 0xb0;
}
pub mod textchatconfigurations {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod textchatmessage {
    pub const archivable: usize = 0x94;
    pub const bubblechatmessageproperties: usize = 0x1f0;
    pub const chatactiontype: usize = 0xa0;
    pub const chatwindowmessageproperties: usize = 0x200;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const formoderation: usize = 0x244;
    pub const ishiddenmessage: usize = 0x245;
    pub const ishistorical: usize = 0x246;
    pub const messageid: usize = 0xb8;
    pub const metadata: usize = 0xd0;
    pub const name: usize = 0x68;
    pub const originaltext: usize = 0xe8;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const prefixtext: usize = 0x110;
    pub const prefixtextinternal: usize = 0x118;
    pub const presetchatversion: usize = 0x130;
    pub const presetid: usize = 0x148;
    pub const rewrittentext: usize = 0x160;
    pub const rewrittentranslation: usize = 0x178;
    pub const sandboxed: usize = 0x94;
    pub const status: usize = 0x240;
    pub const text: usize = 0x1a0;
    pub const textchannel: usize = 0x210;
    pub const textinternal: usize = 0x1a8;
    pub const textsource: usize = 0x220;
    pub const timestamp: usize = 0x230;
    pub const translation: usize = 0x1d0;
    pub const translationinternal: usize = 0x1d8;
    pub const verified: usize = 0x247;
    pub const wasrewritten: usize = 0x248;
}
pub mod textchatmessageproperties {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const prefixtext: usize = 0xa8;
    pub const sandboxed: usize = 0x94;
    pub const text: usize = 0xc0;
    pub const translation: usize = 0xd8;
}
pub mod textchatservice {
    pub const archivable: usize = 0x94;
    pub const chattranslationenabled: usize = 0x1e8;
    pub const chattranslationftuxshown: usize = 0x1e9;
    pub const chattranslationtoggleenabled: usize = 0x1ea;
    pub const chatversion: usize = 0x1e0;
    pub const createdefaultcommands: usize = 0x1eb;
    pub const createdefaulttextchannels: usize = 0x1ec;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const hasseendeprecationdialog: usize = 0x1ed;
    pub const islegacychatdisabled: usize = 0x1ee;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const platformintegratedchat: usize = 0x1e4;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod textdocument {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod textfilterresult {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod textfiltertranslatedresult {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const sourcelanguage: usize = 0x98;
    pub const sourcetext: usize = 0xb0;
}
pub mod textgenerator {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const seed: usize = 0xb0;
    pub const systemprompt: usize = 0x98;
    pub const temperature: usize = 0xb4;
    pub const topp: usize = 0xb8;
}
pub mod textlabel {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const active: usize = 0x340;
    pub const anchorpoint: usize = 0x2f0;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const automaticsize: usize = 0x2f8;
    pub const backgroundcolor3: usize = 0x2d8;
    pub const backgroundtransparency: usize = 0x2fc;
    pub const bordercolor: usize = 0x2e4;
    pub const bordercolor3: usize = 0x2e4;
    pub const bordermode: usize = 0x300;
    pub const bordersizepixel: usize = 0x304;
    pub const clipsdescendants: usize = 0x341;
    pub const confidential: usize = 0xad4;
    pub const contenttext: usize = 0xa10;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const dragbeginconnectioncount: usize = 0x308;
    pub const draggable: usize = 0x342;
    pub const dragstoppedconnectioncount: usize = 0x30c;
    pub const fontface: usize = 0xa88;
    pub const guistate: usize = 0x310;
    pub const inputsink: usize = 0x334;
    pub const interactable: usize = 0x343;
    pub const isnotoccluded: usize = 0x11d;
    pub const layoutorder: usize = 0x314;
    pub const lineheight: usize = 0xab0;
    pub const localizationmatchedsourcetext: usize = 0xa40;
    pub const localizationmatchidentifier: usize = 0xa28;
    pub const localizedtext: usize = 0xa58;
    pub const maxvisiblegraphemes: usize = 0xab4;
    pub const mouseenterconnectioncount: usize = 0x318;
    pub const mouseleaveconnectioncount: usize = 0x31c;
    pub const mousemovedconnectioncount: usize = 0x320;
    pub const mousewheelbackwardconnectioncount: usize = 0x324;
    pub const mousewheelforwardconnectioncount: usize = 0x328;
    pub const name: usize = 0x68;
    pub const nextselectiondown: usize = 0x258;
    pub const nextselectionleft: usize = 0x268;
    pub const nextselectionright: usize = 0x278;
    pub const nextselectionup: usize = 0x288;
    pub const opentypefeatures: usize = 0xa90;
    pub const parent: usize = 0x60;
    pub const position: usize = 0x2a8;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const richtext: usize = 0xad5;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const rotation: usize = 0x32c;
    pub const sandboxed: usize = 0x94;
    pub const selectable: usize = 0x344;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const selectionimageobject: usize = 0x298;
    pub const selectionorder: usize = 0x330;
    pub const selectionrect2d: usize = 0x2b8;
    pub const sink: usize = 0x334;
    pub const size: usize = 0x2c8;
    pub const sizeconstraint: usize = 0x338;
    pub const text: usize = 0xa78;
    pub const textcolor3: usize = 0xa98;
    pub const textdirection: usize = 0xab8;
    pub const textfits: usize = 0xad6;
    pub const textscaled: usize = 0xad7;
    pub const textsize: usize = 0xabc;
    pub const textstrokecolor3: usize = 0xaa4;
    pub const textstroketransparency: usize = 0xac0;
    pub const texttransparency: usize = 0xac4;
    pub const texttruncate: usize = 0xac8;
    pub const textwrapped: usize = 0xad8;
    pub const textxalignment: usize = 0xacc;
    pub const textyalignment: usize = 0xad0;
    pub const totalgroupscale: usize = 0x118;
    pub const visible: usize = 0x345;
    pub const zindex: usize = 0x33c;
}
pub mod textservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod textsource {
    pub const archivable: usize = 0x94;
    pub const cansend: usize = 0xd0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const displayname: usize = 0x98;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const userid: usize = 0xc8;
    pub const useridreplicated: usize = 0xc8;
    pub const username: usize = 0xb0;
}
pub mod texture {
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x240;
    pub const color3: usize = 0x1f8;
    pub const colormap: usize = 0x190;
    pub const colormapcontent: usize = 0x190;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const emissivemaskcontent: usize = 0xc8;
    pub const emissivestrength: usize = 0x220;
    pub const emissivetint: usize = 0x204;
    pub const face: usize = 0x98;
    pub const localizedtexturecontent: usize = 0xf0;
    pub const localtransparencymodifier: usize = 0x224;
    pub const metalnessmap: usize = 0x118;
    pub const metalnessmapcontent: usize = 0x118;
    pub const name: usize = 0x68;
    pub const normalmap: usize = 0x140;
    pub const normalmapcontent: usize = 0x140;
    pub const offsetstudsu: usize = 0x290;
    pub const offsetstudsv: usize = 0x294;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const resamplemode: usize = 0x228;
    pub const rotation: usize = 0x22c;
    pub const roughnessmap: usize = 0x168;
    pub const roughnessmapcontent: usize = 0x168;
    pub const sandboxed: usize = 0x94;
    pub const shiny: usize = 0x230;
    pub const specular: usize = 0x234;
    pub const studspertileu: usize = 0x298;
    pub const studspertilev: usize = 0x29c;
    pub const texture: usize = 0x190;
    pub const texturecontent: usize = 0x190;
    pub const texturepack: usize = 0x1b8;
    pub const texturepackcontent: usize = 0x1b8;
    pub const texturepackmetadata: usize = 0x1e0;
    pub const transparency: usize = 0x238;
    pub const uvoffset: usize = 0x210;
    pub const uvscale: usize = 0x218;
    pub const zindex: usize = 0x23c;
}
pub mod textures {
    pub const texture: usize = 0x190;
    pub const texture_texture: usize = 0xffffffffffffffff;
}
pub mod thirdpartyuserservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const friendcommunicationrestrictionstatus: usize = 0xa4;
    pub const hasactiveuser: usize = 0xac;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const voicechatrestrictionstatus: usize = 0xa8;
}
pub mod timerservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod tool {
    pub const archivable: usize = 0x94;
    pub const canbedropped: usize = 0x440;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x441;
    pub const grip: usize = 0x410;
    pub const gripforward: usize = 0x418;
    pub const grippos: usize = 0x434;
    pub const gripright: usize = 0x410;
    pub const gripup: usize = 0x414;
    pub const levelofdetail: usize = 0x134;
    pub const lodentity: usize = 0xa8;
    pub const manualactivationonly: usize = 0x442;
    pub const modelmeshcframe: usize = 0xf8;
    pub const modelmeshdata: usize = 0xd8;
    pub const modelmeshsize: usize = 0x128;
    pub const modelstreamingmode: usize = 0x138;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const primarypart: usize = 0xb8;
    pub const requireshandle: usize = 0x443;
    pub const sandboxed: usize = 0x94;
    pub const scale: usize = 0x13c;
    pub const scalefactor: usize = 0x13c;
    pub const slimanimationtarget: usize = 0xc8;
    pub const slimhash: usize = 0xe0;
    pub const slimnormalizationdata: usize = 0xe8;
    pub const texturecontent: usize = 0x308;
    pub const textureid: usize = 0x308;
    pub const tooltip: usize = 0x3f8;
    pub const worldpivotdata: usize = 0xf0;
}
pub mod torque {
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0xf8;
    pub const attachment1: usize = 0x118;
    pub const color: usize = 0xd8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa1;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const relativeto: usize = 0x164;
    pub const sandboxed: usize = 0x94;
    pub const torque: usize = 0x158;
    pub const visible: usize = 0xdc;
}
pub mod torsionspringconstraint {
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0xf8;
    pub const attachment1: usize = 0x118;
    pub const coils: usize = 0x158;
    pub const color: usize = 0xd8;
    pub const damping: usize = 0x15c;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa1;
    pub const limitenabled: usize = 0x174;
    pub const limitsenabled: usize = 0x174;
    pub const maxangle: usize = 0x160;
    pub const maxtorque: usize = 0x164;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const radius: usize = 0x168;
    pub const restitution: usize = 0x16c;
    pub const sandboxed: usize = 0x94;
    pub const stiffness: usize = 0x170;
    pub const visible: usize = 0xdc;
}
pub mod totalcounttimeintervalitem {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod touchinputservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod touchtransmitter {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod tracerouteservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod tracerservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod trackerlodcontroller {
    pub const archivable: usize = 0x94;
    pub const audiomode: usize = 0xa0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const videoextrapolationmode: usize = 0xa4;
    pub const videolodmode: usize = 0xa8;
    pub const videomode: usize = 0xac;
}
pub mod trackerstreamanimation {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod trail {
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0x180;
    pub const attachment1: usize = 0x190;
    pub const brightness: usize = 0x1a0;
    pub const color: usize = 0x120;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x1c4;
    pub const facecamera: usize = 0x1c5;
    pub const lifetime: usize = 0x1a4;
    pub const lightemission: usize = 0x1a8;
    pub const lightinfluence: usize = 0x1ac;
    pub const localtransparencymodifier: usize = 0x1b0;
    pub const maxlength: usize = 0x1b4;
    pub const minlength: usize = 0x1b8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const texture: usize = 0x158;
    pub const texturecontent: usize = 0x158;
    pub const texturelength: usize = 0x1bc;
    pub const texturemode: usize = 0x1c0;
    pub const transparency: usize = 0xa0;
    pub const widthscale: usize = 0xe0;
}
pub mod translator {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod tremolosoundeffect {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const depth: usize = 0xe0;
    pub const duty: usize = 0xe4;
    pub const enabled: usize = 0xa4;
    pub const frequency: usize = 0xe8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const priority: usize = 0xa0;
    pub const sandboxed: usize = 0x94;
}
pub mod trianglemeshpart {
    pub const archivable: usize = 0x94;
    pub const audiocancollide: usize = 0x117;
    pub const backparama: usize = 0xa8;
    pub const backparamb: usize = 0xac;
    pub const backsurface: usize = 0xb0;
    pub const backsurfaceinput: usize = 0xb4;
    pub const bottomparama: usize = 0xb8;
    pub const bottomparamb: usize = 0xbc;
    pub const bottomsurface: usize = 0xc0;
    pub const bottomsurfaceinput: usize = 0xc4;
    pub const brickcolor: usize = 0x114;
    pub const castshadow: usize = 0x118;
    pub const collisionfidelity: usize = 0x228;
    pub const color: usize = 0x114;
    pub const convexdecompholder: usize = 0x1b0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const frontparama: usize = 0xc8;
    pub const frontparamb: usize = 0xcc;
    pub const frontsurface: usize = 0xd0;
    pub const frontsurfaceinput: usize = 0xd4;
    pub const inertiamigrated: usize = 0x230;
    pub const leftparama: usize = 0xd8;
    pub const leftparamb: usize = 0xdc;
    pub const leftsurface: usize = 0xe0;
    pub const leftsurfaceinput: usize = 0xe4;
    pub const localtransparencymodifier: usize = 0xe8;
    pub const locked: usize = 0x119;
    pub const massless: usize = 0x11a;
    pub const meshsize: usize = 0x1f8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const pcdrequestid: usize = 0x228;
    pub const physicalconfigdata: usize = 0x1b0;
    pub const predictionmode: usize = 0x97;
    pub const reflectance: usize = 0xec;
    pub const rightparama: usize = 0xf0;
    pub const rightparamb: usize = 0xf4;
    pub const rightsurface: usize = 0xf8;
    pub const rightsurfaceinput: usize = 0xfc;
    pub const sandboxed: usize = 0x94;
    pub const topparama: usize = 0x100;
    pub const topparamb: usize = 0x104;
    pub const topsurface: usize = 0x108;
    pub const topsurfaceinput: usize = 0x10c;
    pub const transparency: usize = 0x110;
    pub const unscaledcofm: usize = 0x204;
    pub const unscaledvolinertiadiags: usize = 0x210;
    pub const unscaledvolinertiaoffdiags: usize = 0x21c;
    pub const unscaledvolume: usize = 0x22c;
}
pub mod trusspart {
    pub const archivable: usize = 0x94;
    pub const audiocancollide: usize = 0x117;
    pub const backparama: usize = 0xa8;
    pub const backparamb: usize = 0xac;
    pub const backsurface: usize = 0xb0;
    pub const backsurfaceinput: usize = 0xb4;
    pub const bottomparama: usize = 0xb8;
    pub const bottomparamb: usize = 0xbc;
    pub const bottomsurface: usize = 0xc0;
    pub const bottomsurfaceinput: usize = 0xc4;
    pub const brickcolor: usize = 0x114;
    pub const castshadow: usize = 0x118;
    pub const color: usize = 0x114;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const frontparama: usize = 0xc8;
    pub const frontparamb: usize = 0xcc;
    pub const frontsurface: usize = 0xd0;
    pub const frontsurfaceinput: usize = 0xd4;
    pub const leftparama: usize = 0xd8;
    pub const leftparamb: usize = 0xdc;
    pub const leftsurface: usize = 0xe0;
    pub const leftsurfaceinput: usize = 0xe4;
    pub const localtransparencymodifier: usize = 0xe8;
    pub const locked: usize = 0x119;
    pub const massless: usize = 0x11a;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const reflectance: usize = 0xec;
    pub const rightparama: usize = 0xf0;
    pub const rightparamb: usize = 0xf4;
    pub const rightsurface: usize = 0xf8;
    pub const rightsurfaceinput: usize = 0xfc;
    pub const sandboxed: usize = 0x94;
    pub const style: usize = 0x1b0;
    pub const topparama: usize = 0x100;
    pub const topparamb: usize = 0x104;
    pub const topsurface: usize = 0x108;
    pub const topsurfaceinput: usize = 0x10c;
    pub const transparency: usize = 0x110;
}
pub mod tween {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const instance: usize = 0xe8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const playbackstate: usize = 0x98;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const tweeninfo: usize = 0xb0;
}
pub mod tweenbase {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const playbackstate: usize = 0x98;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod tweenservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod ugcavatarservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod ugcvalidationservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod uiaspectratioconstraint {
    pub const archivable: usize = 0x94;
    pub const aspectratio: usize = 0xb0;
    pub const aspecttype: usize = 0xb4;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const dominantaxis: usize = 0xb8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod uibase {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod uiblur {
    pub const archivable: usize = 0x94;
    pub const color: usize = 0xa8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xbc;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const strength: usize = 0xb4;
    pub const transparency: usize = 0xb8;
}
pub mod uicomponent {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod uiconstraint {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod uicorner {
    pub const archivable: usize = 0x94;
    pub const bottomleftradius: usize = 0xb0;
    pub const bottomrightradius: usize = 0xb8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const topleftradius: usize = 0xc0;
    pub const toprightradius: usize = 0xc8;
}
pub mod uidragdetector {
    pub const activatedcursoricon: usize = 0xb0;
    pub const activatedcursoriconcontent: usize = 0xb0;
    pub const archivable: usize = 0x94;
    pub const boundingbehavior: usize = 0x180;
    pub const boundingui: usize = 0x100;
    pub const cursoricon: usize = 0xd8;
    pub const cursoriconcontent: usize = 0xd8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const dragaxis: usize = 0x178;
    pub const dragrelativity: usize = 0x184;
    pub const dragrotation: usize = 0x188;
    pub const dragspace: usize = 0x18c;
    pub const dragstyle: usize = 0x190;
    pub const dragudim2: usize = 0x138;
    pub const enabled: usize = 0x1a8;
    pub const maxdragangle: usize = 0x194;
    pub const maxdragtranslation: usize = 0x148;
    pub const mindragangle: usize = 0x198;
    pub const mindragtranslation: usize = 0x158;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const referenceuiinstance: usize = 0x110;
    pub const responsestyle: usize = 0x19c;
    pub const sandboxed: usize = 0x94;
    pub const selectable: usize = 0x1a9;
    pub const selectionmodedragspeed: usize = 0x168;
    pub const selectionmoderotatespeed: usize = 0x1a0;
    pub const uidragspeedaxismapping: usize = 0x1a4;
}
pub mod uidragdetectorservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod uiflexitem {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const flexmode: usize = 0xa8;
    pub const growratio: usize = 0xac;
    pub const itemlinealignment: usize = 0xb0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const shrinkratio: usize = 0xb4;
}
pub mod uigradient {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x138;
    pub const name: usize = 0x68;
    pub const offset: usize = 0x120;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const rotation: usize = 0x128;
    pub const sandboxed: usize = 0x94;
    pub const scale: usize = 0x12c;
    pub const tilemode: usize = 0x130;
    pub const r#type: usize = 0x134;
}
pub mod uigridlayout {
    pub const absolutecontentsize: usize = 0xe0;
    pub const archivable: usize = 0x94;
    pub const cellpadding: usize = 0x140;
    pub const cellsize: usize = 0x150;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const filldirection: usize = 0xe8;
    pub const filldirectionmaxcells: usize = 0x170;
    pub const horizontalalignment: usize = 0xec;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const sortorder: usize = 0xf0;
    pub const startcorner: usize = 0x174;
    pub const verticalalignment: usize = 0xf4;
}
pub mod uigridstylelayout {
    pub const absolutecontentsize: usize = 0xe0;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const filldirection: usize = 0xe8;
    pub const horizontalalignment: usize = 0xec;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const sortorder: usize = 0xf0;
    pub const verticalalignment: usize = 0xf4;
}
pub mod uilayout {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod uilistlayout {
    pub const absolutecontentsize: usize = 0xe0;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const filldirection: usize = 0xe8;
    pub const horizontalalignment: usize = 0xec;
    pub const horizontalflex: usize = 0x150;
    pub const horizontalpadding: usize = 0x140;
    pub const itemlinealignment: usize = 0x154;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const sortorder: usize = 0xf0;
    pub const verticalalignment: usize = 0xf4;
    pub const verticalflex: usize = 0x158;
    pub const verticalpadding: usize = 0x148;
    pub const wraps: usize = 0x15c;
}
pub mod uipadding {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const paddingbottom: usize = 0xa8;
    pub const paddingleft: usize = 0xb0;
    pub const paddingright: usize = 0xb8;
    pub const paddingtop: usize = 0xc0;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod uipagelayout {
    pub const absolutecontentsize: usize = 0xe0;
    pub const animated: usize = 0x15c;
    pub const archivable: usize = 0x94;
    pub const circular: usize = 0x15d;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const easingdirection: usize = 0x150;
    pub const easingstyle: usize = 0x154;
    pub const filldirection: usize = 0xe8;
    pub const gamepadinputenabled: usize = 0x15e;
    pub const horizontalalignment: usize = 0xec;
    pub const name: usize = 0x68;
    pub const padding: usize = 0x148;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const scrollwheelinputenabled: usize = 0x15f;
    pub const sortorder: usize = 0xf0;
    pub const touchinputenabled: usize = 0x160;
    pub const tweentime: usize = 0x158;
    pub const verticalalignment: usize = 0xf4;
}
pub mod uiscale {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const scale: usize = 0xa8;
}
pub mod uishadow {
    pub const archivable: usize = 0x94;
    pub const blurradius: usize = 0xd4;
    pub const color: usize = 0xc8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xe8;
    pub const inset: usize = 0xe9;
    pub const mode: usize = 0xdc;
    pub const name: usize = 0x68;
    pub const offset: usize = 0xa8;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const showbehindparent: usize = 0xea;
    pub const spread: usize = 0xb8;
    pub const transparency: usize = 0xe0;
    pub const zindex: usize = 0xe4;
}
pub mod uisizeconstraint {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const maxsize: usize = 0xb0;
    pub const minsize: usize = 0xb8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod uistroke {
    pub const applystrokemode: usize = 0xc4;
    pub const archivable: usize = 0x94;
    pub const borderoffset: usize = 0xbc;
    pub const borderstrokeposition: usize = 0xc8;
    pub const color: usize = 0xb0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xe0;
    pub const linejoinmode: usize = 0xcc;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const strokesizingmode: usize = 0xd0;
    pub const thickness: usize = 0xd4;
    pub const transparency: usize = 0xd8;
    pub const zindex: usize = 0xdc;
}
pub mod uitablelayout {
    pub const absolutecontentsize: usize = 0xe0;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const filldirection: usize = 0xe8;
    pub const fillemptyspacecolumns: usize = 0x154;
    pub const fillemptyspacerows: usize = 0x155;
    pub const horizontalalignment: usize = 0xec;
    pub const majoraxis: usize = 0x150;
    pub const name: usize = 0x68;
    pub const padding: usize = 0x140;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const sortorder: usize = 0xf0;
    pub const verticalalignment: usize = 0xf4;
}
pub mod uitextsizeconstraint {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const maxtextsize: usize = 0xa8;
    pub const mintextsize: usize = 0xac;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod unionoperation {
    pub const archivable: usize = 0x94;
    pub const assetid: usize = 0x2e0;
    pub const audiocancollide: usize = 0x117;
    pub const backparama: usize = 0xa8;
    pub const backparamb: usize = 0xac;
    pub const backsurface: usize = 0xb0;
    pub const backsurfaceinput: usize = 0xb4;
    pub const bottomparama: usize = 0xb8;
    pub const bottomparamb: usize = 0xbc;
    pub const bottomsurface: usize = 0xc0;
    pub const bottomsurfaceinput: usize = 0xc4;
    pub const brickcolor: usize = 0x114;
    pub const castshadow: usize = 0x118;
    pub const childdata: usize = 0x308;
    pub const childdata2: usize = 0x358;
    pub const collisionfidelity: usize = 0x228;
    pub const color: usize = 0x114;
    pub const componentindex: usize = 0x370;
    pub const content: usize = 0x2e0;
    pub const convexdecompholder: usize = 0x1b0;
    pub const datacost: usize = 0xb0;
    pub const dcdpropertydata: usize = 0x320;
    pub const definescapabilities: usize = 0x94;
    pub const formfactor: usize = 0x374;
    pub const frontparama: usize = 0xc8;
    pub const frontparamb: usize = 0xcc;
    pub const frontsurface: usize = 0xd0;
    pub const frontsurfaceinput: usize = 0xd4;
    pub const inertiamigrated: usize = 0x230;
    pub const initialsize: usize = 0x1f8;
    pub const leftparama: usize = 0xd8;
    pub const leftparamb: usize = 0xdc;
    pub const leftsurface: usize = 0xe0;
    pub const leftsurfaceinput: usize = 0xe4;
    pub const localtransparencymodifier: usize = 0xe8;
    pub const locked: usize = 0x119;
    pub const massless: usize = 0x11a;
    pub const meshdata: usize = 0x338;
    pub const meshdata2: usize = 0x368;
    pub const meshsize: usize = 0x1f8;
    pub const name: usize = 0x68;
    pub const offcentered: usize = 0x384;
    pub const parent: usize = 0x60;
    pub const pcdrequestid: usize = 0x228;
    pub const physicalconfigdata: usize = 0x1b0;
    pub const predictionmode: usize = 0x97;
    pub const reflectance: usize = 0xec;
    pub const renderfidelity: usize = 0x378;
    pub const rightparama: usize = 0xf0;
    pub const rightparamb: usize = 0xf4;
    pub const rightsurface: usize = 0xf8;
    pub const rightsurfaceinput: usize = 0xfc;
    pub const sandboxed: usize = 0x94;
    pub const smoothingangle: usize = 0x37c;
    pub const solidmeshholder: usize = 0x2a0;
    pub const topparama: usize = 0x100;
    pub const topparamb: usize = 0x104;
    pub const topsurface: usize = 0x108;
    pub const topsurfaceinput: usize = 0x10c;
    pub const transparency: usize = 0x110;
    pub const trianglecount: usize = 0x380;
    pub const unscaledcofm: usize = 0x204;
    pub const unscaledvolinertiadiags: usize = 0x210;
    pub const unscaledvolinertiaoffdiags: usize = 0x21c;
    pub const unscaledvolume: usize = 0x22c;
    pub const usepartcolor: usize = 0x385;
}
pub mod universalconstraint {
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0xf8;
    pub const attachment1: usize = 0x118;
    pub const color: usize = 0xd8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa1;
    pub const limitsenabled: usize = 0x164;
    pub const maxangle: usize = 0x158;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const radius: usize = 0x15c;
    pub const restitution: usize = 0x160;
    pub const sandboxed: usize = 0x94;
    pub const visible: usize = 0xdc;
}
pub mod unreliableremoteevent {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod unvalidatedassetservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod usergamesettings {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod userinputservice {
    pub const accelerometerenabled: usize = 0xd4;
    pub const archivable: usize = 0x94;
    pub const bottombarsize: usize = 0xb0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const gamepadenabled: usize = 0x33a;
    pub const gyroscopeenabled: usize = 0xd6;
    pub const keyboardenabled: usize = 0xd7;
    pub const legacyinputeventsenabled: usize = 0xd8;
    pub const mouseenabled: usize = 0xd9;
    pub const name: usize = 0x68;
    pub const navbarsize: usize = 0xb8;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const preferredinput: usize = 0xd0;
    pub const rightbarsize: usize = 0xc0;
    pub const sandboxed: usize = 0x94;
    pub const statusbarsize: usize = 0xc8;
    pub const touchenabled: usize = 0xda;
    pub const touchscreenenabled: usize = 0xdb;
}
pub mod userservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod usersettings {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod userstorageservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod value {
    pub const value: usize = 0xa0;
}
pub mod valuebase {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod valuecurve {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod vector2 {
    pub const x: usize = 0x0;
    pub const y: usize = 0x4;
}
pub mod vector3 {
    pub const x: usize = 0x0;
    pub const y: usize = 0x4;
    pub const z: usize = 0x8;
}
pub mod vector3curve {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod vector3value {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const value: usize = 0xa0;
}
pub mod vectorforce {
    pub const applyatcenterofmass: usize = 0x168;
    pub const archivable: usize = 0x94;
    pub const attachment0: usize = 0xf8;
    pub const attachment1: usize = 0x118;
    pub const color: usize = 0xd8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa1;
    pub const force: usize = 0x158;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const relativeto: usize = 0x164;
    pub const sandboxed: usize = 0x94;
    pub const visible: usize = 0xdc;
}
pub mod vehiclecontroller {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod vehicleseat {
    pub const archivable: usize = 0x94;
    pub const arehingesdetected: usize = 0x338;
    pub const audiocancollide: usize = 0x117;
    pub const backparama: usize = 0xa8;
    pub const backparamb: usize = 0xac;
    pub const backsurface: usize = 0xb0;
    pub const backsurfaceinput: usize = 0xb4;
    pub const bottomparama: usize = 0xb8;
    pub const bottomparamb: usize = 0xbc;
    pub const bottomsurface: usize = 0xc0;
    pub const bottomsurfaceinput: usize = 0xc4;
    pub const brickcolor: usize = 0x114;
    pub const castshadow: usize = 0x118;
    pub const color: usize = 0x114;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const disabled: usize = 0x214;
    pub const frontparama: usize = 0xc8;
    pub const frontparamb: usize = 0xcc;
    pub const frontsurface: usize = 0xd0;
    pub const frontsurfaceinput: usize = 0xd4;
    pub const headsupdisplay: usize = 0x215;
    pub const leftparama: usize = 0xd8;
    pub const leftparamb: usize = 0xdc;
    pub const leftsurface: usize = 0xe0;
    pub const leftsurfaceinput: usize = 0xe4;
    pub const localtransparencymodifier: usize = 0xe8;
    pub const locked: usize = 0x119;
    pub const massless: usize = 0x11a;
    pub const maxspeed: usize = 0x200;
    pub const name: usize = 0x68;
    pub const occupant: usize = 0x1e0;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const reflectance: usize = 0xec;
    pub const rightparama: usize = 0xf0;
    pub const rightparamb: usize = 0xf4;
    pub const rightsurface: usize = 0xf8;
    pub const rightsurfaceinput: usize = 0xfc;
    pub const sandboxed: usize = 0x94;
    pub const steerfloat: usize = 0x204;
    pub const throttlefloat: usize = 0x208;
    pub const topparama: usize = 0x100;
    pub const topparamb: usize = 0x104;
    pub const topsurface: usize = 0x108;
    pub const topsurfaceinput: usize = 0x10c;
    pub const torque: usize = 0x20c;
    pub const transparency: usize = 0x110;
    pub const turnspeed: usize = 0x210;
}
pub mod velocitymotor {
    pub const active: usize = 0x130;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa0;
    pub const hole: usize = 0x178;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod versioncontrolservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const scriptcollabenabled: usize = 0x100;
    pub const scriptcollabversionhistoryenabled: usize = 0x101;
}
pub mod videocapture {
    pub const capturetime: usize = 0x78;
    pub const capturetype: usize = 0x70;
    pub const timelength: usize = 0x270;
}
pub mod videocaptureservice {
    pub const archivable: usize = 0x94;
    pub const cameraid: usize = 0xb0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod videodeviceinput {
    pub const archivable: usize = 0x94;
    pub const capturequality: usize = 0x180;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod videodisplay {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const active: usize = 0x340;
    pub const anchorpoint: usize = 0x2f0;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const automaticsize: usize = 0x2f8;
    pub const backgroundcolor3: usize = 0x2d8;
    pub const backgroundtransparency: usize = 0x2fc;
    pub const bordercolor: usize = 0x2e4;
    pub const bordercolor3: usize = 0x2e4;
    pub const bordermode: usize = 0x300;
    pub const bordersizepixel: usize = 0x304;
    pub const clipsdescendants: usize = 0x341;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const dragbeginconnectioncount: usize = 0x308;
    pub const draggable: usize = 0x342;
    pub const dragstoppedconnectioncount: usize = 0x30c;
    pub const guistate: usize = 0x310;
    pub const inputsink: usize = 0x334;
    pub const interactable: usize = 0x343;
    pub const isnotoccluded: usize = 0x11d;
    pub const layoutorder: usize = 0x314;
    pub const mouseenterconnectioncount: usize = 0x318;
    pub const mouseleaveconnectioncount: usize = 0x31c;
    pub const mousemovedconnectioncount: usize = 0x320;
    pub const mousewheelbackwardconnectioncount: usize = 0x324;
    pub const mousewheelforwardconnectioncount: usize = 0x328;
    pub const name: usize = 0x68;
    pub const nextselectiondown: usize = 0x258;
    pub const nextselectionleft: usize = 0x268;
    pub const nextselectionright: usize = 0x278;
    pub const nextselectionup: usize = 0x288;
    pub const parent: usize = 0x60;
    pub const position: usize = 0x2a8;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const resamplemode: usize = 0x73c;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const rotation: usize = 0x32c;
    pub const sandboxed: usize = 0x94;
    pub const scaletype: usize = 0x740;
    pub const selectable: usize = 0x344;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const selectionimageobject: usize = 0x298;
    pub const selectionorder: usize = 0x330;
    pub const selectionrect2d: usize = 0x2b8;
    pub const sink: usize = 0x334;
    pub const size: usize = 0x2c8;
    pub const sizeconstraint: usize = 0x338;
    pub const tilesize: usize = 0x710;
    pub const totalgroupscale: usize = 0x118;
    pub const videocolor3: usize = 0x720;
    pub const videorectoffset: usize = 0x72c;
    pub const videorectsize: usize = 0x734;
    pub const videotransparency: usize = 0x744;
    pub const visible: usize = 0x345;
    pub const zindex: usize = 0x33c;
}
pub mod videoframe {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const active: usize = 0x340;
    pub const anchorpoint: usize = 0x2f0;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const automaticsize: usize = 0x2f8;
    pub const backgroundcolor3: usize = 0x2d8;
    pub const backgroundtransparency: usize = 0x2fc;
    pub const bordercolor: usize = 0x2e4;
    pub const bordercolor3: usize = 0x2e4;
    pub const bordermode: usize = 0x300;
    pub const bordersizepixel: usize = 0x304;
    pub const clipsdescendants: usize = 0x341;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const dragbeginconnectioncount: usize = 0x308;
    pub const draggable: usize = 0x342;
    pub const dragstoppedconnectioncount: usize = 0x30c;
    pub const guistate: usize = 0x310;
    pub const inputsink: usize = 0x334;
    pub const interactable: usize = 0x343;
    pub const internalvideousage: usize = 0x6b8;
    pub const internalvideousagelabel: usize = 0x690;
    pub const isnotoccluded: usize = 0x11d;
    pub const layoutorder: usize = 0x314;
    pub const looped: usize = 0x6d0;
    pub const maximumresolution: usize = 0x6bc;
    pub const mouseenterconnectioncount: usize = 0x318;
    pub const mouseleaveconnectioncount: usize = 0x31c;
    pub const mousemovedconnectioncount: usize = 0x320;
    pub const mousewheelbackwardconnectioncount: usize = 0x324;
    pub const mousewheelforwardconnectioncount: usize = 0x328;
    pub const name: usize = 0x68;
    pub const nextselectiondown: usize = 0x258;
    pub const nextselectionleft: usize = 0x268;
    pub const nextselectionright: usize = 0x278;
    pub const nextselectionup: usize = 0x288;
    pub const parent: usize = 0x60;
    pub const playing: usize = 0x6d1;
    pub const playingreplicating: usize = 0x6d1;
    pub const position: usize = 0x2a8;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const rolloffmaxdistance: usize = 0x6c0;
    pub const rolloffmindistance: usize = 0x6c4;
    pub const rolloffmode: usize = 0x6c8;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const rotation: usize = 0x32c;
    pub const sandboxed: usize = 0x94;
    pub const selectable: usize = 0x344;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const selectionimageobject: usize = 0x298;
    pub const selectionorder: usize = 0x330;
    pub const selectionrect2d: usize = 0x2b8;
    pub const sink: usize = 0x334;
    pub const size: usize = 0x2c8;
    pub const sizeconstraint: usize = 0x338;
    pub const timeposition: usize = 0x6b0;
    pub const timepositionreplicating: usize = 0x6b0;
    pub const totalgroupscale: usize = 0x118;
    pub const video: usize = 0x668;
    pub const videocontent: usize = 0x668;
    pub const visible: usize = 0x345;
    pub const volume: usize = 0x6cc;
    pub const zindex: usize = 0x33c;
}
pub mod videoplayer {
    pub const archivable: usize = 0x94;
    pub const autoloadinstudio: usize = 0x178;
    pub const autoplayinstudio: usize = 0x179;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const internalvideousage: usize = 0x168;
    pub const internalvideousagelabel: usize = 0x148;
    pub const isplaying: usize = 0x17a;
    pub const looping: usize = 0x17b;
    pub const maximumresolution: usize = 0x16c;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const playbackspeed: usize = 0x170;
    pub const playingreplicating: usize = 0x17c;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const timeposition: usize = 0x160;
    pub const videocontent: usize = 0x120;
    pub const volume: usize = 0x174;
}
pub mod videosampler {
}
pub mod videoscreencaptureservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod videoservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod viewportcamera {
    pub const archivable: usize = 0x94;
    pub const camerasubject: usize = 0xa8;
    pub const cameratype: usize = 0x118;
    pub const cframe: usize = 0xb8;
    pub const coordinateframe: usize = 0xb8;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const diagonalfieldofview: usize = 0x11c;
    pub const fieldofview: usize = 0x120;
    pub const fieldofviewmode: usize = 0x124;
    pub const focus: usize = 0xe8;
    pub const headlocked: usize = 0x144;
    pub const headscale: usize = 0x128;
    pub const maxaxisfieldofview: usize = 0x12c;
    pub const name: usize = 0x68;
    pub const nearplanez: usize = 0x130;
    pub const orthographicmode: usize = 0x134;
    pub const orthographicsize: usize = 0x138;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const projectiontype: usize = 0x13c;
    pub const sandboxed: usize = 0x94;
    pub const viewstretch: usize = 0x140;
    pub const vrtiltandrollenabled: usize = 0x145;
}
pub mod viewportframe {
    pub const absoluteposition: usize = 0xf4;
    pub const absoluterotation: usize = 0xd0;
    pub const absolutesize: usize = 0xfc;
    pub const active: usize = 0x340;
    pub const ambient: usize = 0x6a8;
    pub const anchorpoint: usize = 0x2f0;
    pub const archivable: usize = 0x94;
    pub const autolocalize: usize = 0x11c;
    pub const automaticsize: usize = 0x2f8;
    pub const backgroundcolor3: usize = 0x2d8;
    pub const backgroundtransparency: usize = 0x2fc;
    pub const bordercolor: usize = 0x2e4;
    pub const bordercolor3: usize = 0x2e4;
    pub const bordermode: usize = 0x300;
    pub const bordersizepixel: usize = 0x304;
    pub const cameracframe: usize = 0x678;
    pub const camerafieldofview: usize = 0x6d8;
    pub const clipsdescendants: usize = 0x341;
    pub const currentcamera: usize = 0x668;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const dragbeginconnectioncount: usize = 0x308;
    pub const draggable: usize = 0x342;
    pub const dragstoppedconnectioncount: usize = 0x30c;
    pub const guistate: usize = 0x310;
    pub const imagecolor3: usize = 0x6b4;
    pub const imagetransparency: usize = 0x6dc;
    pub const inputsink: usize = 0x334;
    pub const interactable: usize = 0x343;
    pub const ismirrored: usize = 0x6e0;
    pub const isnotoccluded: usize = 0x11d;
    pub const layoutorder: usize = 0x314;
    pub const lightcolor: usize = 0x6c0;
    pub const lightdirection: usize = 0x6cc;
    pub const mouseenterconnectioncount: usize = 0x318;
    pub const mouseleaveconnectioncount: usize = 0x31c;
    pub const mousemovedconnectioncount: usize = 0x320;
    pub const mousewheelbackwardconnectioncount: usize = 0x324;
    pub const mousewheelforwardconnectioncount: usize = 0x328;
    pub const name: usize = 0x68;
    pub const nextselectiondown: usize = 0x258;
    pub const nextselectionleft: usize = 0x268;
    pub const nextselectionright: usize = 0x278;
    pub const nextselectionup: usize = 0x288;
    pub const parent: usize = 0x60;
    pub const position: usize = 0x2a8;
    pub const predictionmode: usize = 0x97;
    pub const rawrect2d: usize = 0xfc;
    pub const replicatedinsertionorder: usize = 0x104;
    pub const rootlocalizationtable: usize = 0xc0;
    pub const rotation: usize = 0x32c;
    pub const sandboxed: usize = 0x94;
    pub const selectable: usize = 0x344;
    pub const selectionbehaviordown: usize = 0x108;
    pub const selectionbehaviorleft: usize = 0x10c;
    pub const selectionbehaviorright: usize = 0x110;
    pub const selectionbehaviorup: usize = 0x114;
    pub const selectiongroup: usize = 0x11e;
    pub const selectionimageobject: usize = 0x298;
    pub const selectionorder: usize = 0x330;
    pub const selectionrect2d: usize = 0x2b8;
    pub const sink: usize = 0x334;
    pub const size: usize = 0x2c8;
    pub const sizeconstraint: usize = 0x338;
    pub const totalgroupscale: usize = 0x118;
    pub const visible: usize = 0x345;
    pub const zindex: usize = 0x33c;
}
pub mod virtualfilesystem {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod virtualinput {
    pub const screeninsets: usize = 0x58;
}
pub mod virtualinputmanager {
    pub const additionalluastate: usize = 0x120;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod virtualuser {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod visibilitycheckdispatcher {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod visit {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod visualengine {
    pub const fakedatamodel: usize = 0xd90;
    pub const pointer: usize = 0x7a77a38;
    pub const renderview: usize = 0xc40;
    pub const viewmatrix: usize = 0x1a0;
}
pub mod visualizationmode {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xc8;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const title: usize = 0x98;
    pub const tooltip: usize = 0xb0;
}
pub mod visualizationmodecategory {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xb0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const title: usize = 0x98;
}
pub mod visualizationmodeservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod voicechatinternal {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod voicechatservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const defaultdistanceattenuation: usize = 0x1e0;
    pub const definescapabilities: usize = 0x94;
    pub const enabledefaultvoice: usize = 0x1ec;
    pub const enablevoicevolumecontrols: usize = 0x1e4;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const useaudioapi: usize = 0x1e8;
    pub const usenewaudioapi: usize = 0x1ed;
    pub const usenewcontrolpaths: usize = 0x1ee;
    pub const usenewjoinflow: usize = 0x1ef;
    pub const usestreamswitching: usize = 0x1f0;
    pub const voicechatenabledforplaceonrcc: usize = 0x1f1;
    pub const voicechatenabledforuniverseonrcc: usize = 0x1f2;
}
pub mod voxelbuffer {
}
pub mod vrservice {
    pub const archivable: usize = 0x94;
    pub const automaticscaling: usize = 0xf8;
    pub const avatargestures: usize = 0x114;
    pub const controllermodels: usize = 0xfc;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const didpointerhit: usize = 0x115;
    pub const fadeoutviewoncollision: usize = 0x116;
    pub const guiinputusercframe: usize = 0x100;
    pub const laserpointer: usize = 0x104;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const pointerhitcframe: usize = 0xc8;
    pub const predictionmode: usize = 0x97;
    pub const presentationmode: usize = 0x108;
    pub const questaswstate: usize = 0x117;
    pub const questdisplayrefreshrate: usize = 0x10c;
    pub const sandboxed: usize = 0x94;
    pub const vrdeviceavailable: usize = 0x118;
    pub const vrdevicename: usize = 0xb0;
    pub const vrenabled: usize = 0x119;
    pub const vrsessionactive: usize = 0x11a;
    pub const vrsessionstate: usize = 0x110;
}
pub mod websocketclient {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod websocketservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod webstreamclient {
}
pub mod webviewservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod wedgepart {
    pub const archivable: usize = 0x94;
    pub const audiocancollide: usize = 0x117;
    pub const backparama: usize = 0xa8;
    pub const backparamb: usize = 0xac;
    pub const backsurface: usize = 0xb0;
    pub const backsurfaceinput: usize = 0xb4;
    pub const bottomparama: usize = 0xb8;
    pub const bottomparamb: usize = 0xbc;
    pub const bottomsurface: usize = 0xc0;
    pub const bottomsurfaceinput: usize = 0xc4;
    pub const brickcolor: usize = 0x114;
    pub const castshadow: usize = 0x118;
    pub const color: usize = 0x114;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const formfactor: usize = 0x1a8;
    pub const formfactorraw: usize = 0x1a8;
    pub const frontparama: usize = 0xc8;
    pub const frontparamb: usize = 0xcc;
    pub const frontsurface: usize = 0xd0;
    pub const frontsurfaceinput: usize = 0xd4;
    pub const leftparama: usize = 0xd8;
    pub const leftparamb: usize = 0xdc;
    pub const leftsurface: usize = 0xe0;
    pub const leftsurfaceinput: usize = 0xe4;
    pub const localtransparencymodifier: usize = 0xe8;
    pub const locked: usize = 0x119;
    pub const massless: usize = 0x11a;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const reflectance: usize = 0xec;
    pub const rightparama: usize = 0xf0;
    pub const rightparamb: usize = 0xf4;
    pub const rightsurface: usize = 0xf8;
    pub const rightsurfaceinput: usize = 0xfc;
    pub const sandboxed: usize = 0x94;
    pub const topparama: usize = 0x100;
    pub const topparamb: usize = 0x104;
    pub const topsurface: usize = 0x108;
    pub const topsurfaceinput: usize = 0x10c;
    pub const transparency: usize = 0x110;
}
pub mod weld {
    pub const active: usize = 0x130;
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xa0;
    pub const enableskinning: usize = 0x170;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const part0: usize = 0x100;
    pub const part1: usize = 0x110;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod weldconstraint {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0xc0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const part0: usize = 0xa0;
    pub const part0internal: usize = 0xa0;
    pub const part1: usize = 0xb0;
    pub const part1internal: usize = 0xb0;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const state: usize = 0xc0;
}
pub mod windowprotocolservice {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod wire {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const sourceinstance: usize = 0xd0;
    pub const sourcename: usize = 0xa0;
    pub const targetinstance: usize = 0xe0;
    pub const targetname: usize = 0xb8;
}
pub mod wireframehandleadornment {
    pub const adorncullingmode: usize = 0x13c;
    pub const adornee: usize = 0xd8;
    pub const alwaysontop: usize = 0x144;
    pub const archivable: usize = 0x94;
    pub const cframe: usize = 0x100;
    pub const color: usize = 0xc0;
    pub const color3: usize = 0xc0;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const gizmoreference: usize = 0xf0;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const scale: usize = 0x18c;
    pub const sizerelativeoffset: usize = 0x130;
    pub const thickness: usize = 0x198;
    pub const transparency: usize = 0xcc;
    pub const visible: usize = 0xd0;
    pub const zindex: usize = 0x140;
}
pub mod workspace {
    pub const airdensity: usize = 0x49c;
    pub const airturbulenceintensity: usize = 0x4a0;
    pub const allowthirdpartysales: usize = 0x554;
    pub const archivable: usize = 0x94;
    pub const authoritymode: usize = 0x4a4;
    pub const autosimulate: usize = 0x334;
    pub const avatarunificationmode: usize = 0x4a8;
    pub const clientanimatorthrottling: usize = 0x4ac;
    pub const currentcamera: usize = 0x468;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const distributedgametime: usize = 0x488;
    pub const enableslimavatars: usize = 0x4b0;
    pub const expandedterrain: usize = 0x4b4;
    pub const explicitautojoints: usize = 0x555;
    pub const fallheightenabled: usize = 0x556;
    pub const fluidforces: usize = 0x4b8;
    pub const globalwind: usize = 0x498;
    pub const gravitydirection: usize = 0x310;
    pub const ikcontrolconstraintsupport: usize = 0x4bc;
    pub const improvedphysicsreplication: usize = 0x4c0;
    pub const inputsinkenabled: usize = 0x4c4;
    pub const insertpoint: usize = 0x390;
    pub const interpolationthrottling: usize = 0x4c8;
    pub const layeredclothingcacheoptimizations: usize = 0x4cc;
    pub const levelofdetail: usize = 0x134;
    pub const lodentity: usize = 0xa8;
    pub const luautypecheckmode: usize = 0x4d0;
    pub const maptvremotetogamepadkeycodes: usize = 0x4d4;
    pub const meshpartheadsandaccessories: usize = 0x4d8;
    pub const meshstreamingandimprovedlods: usize = 0x4dc;
    pub const modelmeshcframe: usize = 0xf8;
    pub const modelmeshdata: usize = 0xd8;
    pub const modelmeshsize: usize = 0x128;
    pub const modelstreamingbehavior: usize = 0x4e0;
    pub const modelstreamingmode: usize = 0x138;
    pub const name: usize = 0x68;
    pub const nextgenerationphysicssolver: usize = 0x4e4;
    pub const nextgenerationreplication: usize = 0x4ec;
    pub const nextgenerationreplicationalias: usize = 0x4ec;
    pub const nextgenerationreplicationstorage: usize = 0x4ec;
    pub const parent: usize = 0x60;
    pub const particlesusedynamicwind: usize = 0x4f0;
    pub const pathfindinguseimprovedsearch: usize = 0x4f4;
    pub const physicssteppingmethod: usize = 0x4f8;
    pub const playercharacterdestroybehavior: usize = 0x4fc;
    pub const playerscriptsuseinputactionsystem: usize = 0x504;
    pub const playerscriptsuseinputactionsystemalias: usize = 0x504;
    pub const playerscriptsuseinputactionsystemstorage: usize = 0x504;
    pub const predictionmode: usize = 0x97;
    pub const predictivestreamingmode: usize = 0x508;
    pub const primarypart: usize = 0xb8;
    pub const readonlygravity: usize = 0x988;
    pub const rejectcharacterdeletions: usize = 0x50c;
    pub const renderingcacheoptimizations: usize = 0x510;
    pub const replicateinstancedestroysetting: usize = 0xffffffffffffffff;
    pub const replicationfrequency: usize = 0x514;
    pub const replicationthroughput: usize = 0x518;
    pub const retargeting: usize = 0x51c;
    pub const sandboxed: usize = 0x94;
    pub const sandboxedinstancemode: usize = 0x520;
    pub const scale: usize = 0x13c;
    pub const scalefactor: usize = 0x13c;
    pub const signalbehavior: usize = 0x528;
    pub const signalbehavior2: usize = 0x528;
    pub const signalbehavioralias: usize = 0x528;
    pub const signalbehaviorstorage: usize = 0x528;
    pub const simulationrate: usize = 0x32c;
    pub const slimanimationtarget: usize = 0xc8;
    pub const slimhash: usize = 0xe0;
    pub const slimnormalizationdata: usize = 0xe8;
    pub const streamingadaptiveradius: usize = 0x557;
    pub const streamingenabledstorage: usize = 0x558;
    pub const streamingintegritymode: usize = 0x530;
    pub const streamingminradius: usize = 0x534;
    pub const streamingpausemode: usize = 0x530;
    pub const streamingtargetradius: usize = 0x538;
    pub const streamoutbehavior: usize = 0x52c;
    pub const terrain: usize = 0x478;
    pub const terrainweldsfixed: usize = 0x559;
    pub const throttlelevel: usize = 0x53c;
    pub const touchesusecollisiongroups: usize = 0x55a;
    pub const toucheventsusecollisiongroups: usize = 0x540;
    pub const usefixedsimulation: usize = 0x548;
    pub const usefixedsimulationalias: usize = 0x548;
    pub const usefixedsimulationstorage: usize = 0x548;
    pub const usenewluautypesolver: usize = 0x54c;
    pub const validateenabledproximityprompt: usize = 0x550;
    pub const watermarkhash: usize = 0x440;
    pub const wind: usize = 0x330;
    pub const winddirection: usize = 0x31c;
    pub const world: usize = 0x3d0;
    pub const worldpivotdata: usize = 0xf0;
}
pub mod world {
    pub const fallenpartsdestroyheight: usize = 0x284;
    pub const fallenpartsdestroyheightfallback: usize = 0x288;
    pub const gravity: usize = 0x290;
    pub const gravityfallback: usize = 0x294;
    pub const primitives: usize = 0x2f8;
    pub const worldsteps: usize = 0x880;
}
pub mod world_root {
    pub const findpartonray: usize = 0x5dafd66;
    pub const findpartonray_with_ignore_list: usize = 0x5db0078;
    pub const findpartonray_with_whitelist: usize = 0x5db012a;
}
pub mod worldmodel {
    pub const archivable: usize = 0x94;
    pub const autosimulate: usize = 0x334;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const gravitydirection: usize = 0x310;
    pub const levelofdetail: usize = 0x134;
    pub const lodentity: usize = 0xa8;
    pub const modelmeshcframe: usize = 0xf8;
    pub const modelmeshdata: usize = 0xd8;
    pub const modelmeshsize: usize = 0x128;
    pub const modelstreamingmode: usize = 0x138;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const primarypart: usize = 0xb8;
    pub const sandboxed: usize = 0x94;
    pub const scale: usize = 0x13c;
    pub const scalefactor: usize = 0x13c;
    pub const simulationrate: usize = 0x32c;
    pub const slimanimationtarget: usize = 0xc8;
    pub const slimhash: usize = 0xe0;
    pub const slimnormalizationdata: usize = 0xe8;
    pub const useworkspacecollisiongroups: usize = 0x438;
    pub const wind: usize = 0x330;
    pub const winddirection: usize = 0x31c;
    pub const worldpivotdata: usize = 0xf0;
}
pub mod worldroot {
    pub const archivable: usize = 0x94;
    pub const autosimulate: usize = 0x334;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const gravitydirection: usize = 0x310;
    pub const levelofdetail: usize = 0x134;
    pub const lodentity: usize = 0xa8;
    pub const modelmeshcframe: usize = 0xf8;
    pub const modelmeshdata: usize = 0xd8;
    pub const modelmeshsize: usize = 0x128;
    pub const modelstreamingmode: usize = 0x138;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const primarypart: usize = 0xb8;
    pub const sandboxed: usize = 0x94;
    pub const scale: usize = 0x13c;
    pub const scalefactor: usize = 0x13c;
    pub const simulationrate: usize = 0x32c;
    pub const slimanimationtarget: usize = 0xc8;
    pub const slimhash: usize = 0xe0;
    pub const slimnormalizationdata: usize = 0xe8;
    pub const wind: usize = 0x330;
    pub const winddirection: usize = 0x31c;
    pub const worldpivotdata: usize = 0xf0;
}
pub mod wrapcontentprovider {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
}
pub mod wrapdeformer {
    pub const archivable: usize = 0x94;
    pub const cagemeshcontent: usize = 0xa0;
    pub const cagemeshid: usize = 0xa0;
    pub const cageorigin: usize = 0x130;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const hsrassetid: usize = 0xc8;
    pub const hsrcontent: usize = 0xc8;
    pub const hsrdata: usize = 0x120;
    pub const hsrmeshiddata: usize = 0x128;
    pub const importinprocess: usize = 0x190;
    pub const importorigin: usize = 0x160;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const temporarycagemeshcontent: usize = 0xf0;
    pub const temporarycagemeshid: usize = 0xf0;
}
pub mod wraplayer {
    pub const archivable: usize = 0x94;
    pub const autoskin: usize = 0x3cc;
    pub const bindoffset: usize = 0x348;
    pub const cagemeshcontent: usize = 0xa0;
    pub const cagemeshid: usize = 0xa0;
    pub const cageorigin: usize = 0x130;
    pub const color: usize = 0x3a8;
    pub const datacost: usize = 0xb0;
    pub const debugmode: usize = 0x3d0;
    pub const definescapabilities: usize = 0x94;
    pub const enabled: usize = 0x3e4;
    pub const hsrassetid: usize = 0xc8;
    pub const hsrcontent: usize = 0xc8;
    pub const hsrdata: usize = 0x120;
    pub const hsrmeshiddata: usize = 0x128;
    pub const importinprocess: usize = 0x190;
    pub const importorigin: usize = 0x160;
    pub const maxsize: usize = 0x3b4;
    pub const name: usize = 0x68;
    pub const nonuniformscalecontent: usize = 0x280;
    pub const offset: usize = 0x3c0;
    pub const order: usize = 0x3d4;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const puffiness: usize = 0x3d8;
    pub const referencemeshcontent: usize = 0x2a8;
    pub const referencemeshid: usize = 0x2a8;
    pub const referenceorigin: usize = 0x378;
    pub const rotateuniformscalecontent: usize = 0x2d0;
    pub const sandboxed: usize = 0x94;
    pub const shrinkfactor: usize = 0x3dc;
    pub const targetshaping: usize = 0x3e0;
    pub const temporarycagemeshcontent: usize = 0xf0;
    pub const temporarycagemeshid: usize = 0xf0;
    pub const temporaryreferenceid: usize = 0x2f8;
    pub const temporaryreferencemeshcontent: usize = 0x2f8;
    pub const uniformscalecontent: usize = 0x320;
}
pub mod wraptarget {
    pub const archivable: usize = 0x94;
    pub const cagemeshcontent: usize = 0xa0;
    pub const cagemeshid: usize = 0xa0;
    pub const cageorigin: usize = 0x130;
    pub const color: usize = 0x280;
    pub const datacost: usize = 0xb0;
    pub const debugmode: usize = 0x28c;
    pub const definescapabilities: usize = 0x94;
    pub const hsrassetid: usize = 0xc8;
    pub const hsrcontent: usize = 0xc8;
    pub const hsrdata: usize = 0x120;
    pub const hsrmeshiddata: usize = 0x128;
    pub const importinprocess: usize = 0x190;
    pub const importorigin: usize = 0x160;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const stiffness: usize = 0x290;
    pub const temporarycagemeshcontent: usize = 0xf0;
    pub const temporarycagemeshid: usize = 0xf0;
}
pub mod wraptexturetransfer {
    pub const archivable: usize = 0x94;
    pub const datacost: usize = 0xb0;
    pub const definescapabilities: usize = 0x94;
    pub const name: usize = 0x68;
    pub const parent: usize = 0x60;
    pub const predictionmode: usize = 0x97;
    pub const sandboxed: usize = 0x94;
    pub const uvmaxbound: usize = 0xc0;
    pub const uvminbound: usize = 0xc8;
}
