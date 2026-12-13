export interface AugmentServiceStatus {
  enabled: boolean;
  modelReady: boolean;
  modelPath: string;
  dictionaryCount: number;
  liveInGame: boolean;
  inChampSelect: boolean;
  detectedChampion: string | null;
  liveAllyChampions: string[];
  liveEnemyChampions: string[];
  manualChampion: string | null;
  selectedBuildKey: string | null;
  overlayVisible: boolean;
  guideVisible: boolean;
  /** Opened from the main window: shows every enabled panel, in or out of a game. */
  guideManualOpen: boolean;
  guideCollapsed: boolean;
  guideOpacity: number;
  clickThrough: boolean;
  excludeFromCapture: boolean;
  showGuideInChampSelect: boolean;
  autoItemSets: boolean;
  /** Floating-window panels that have content right now. */
  overlayAvailablePanels: string[];
  isDarkMode: boolean;
  designTheme: string;
  appearanceMode: string | null;
  apiIncompatible: boolean;
  lastError: string | null;
}

export interface HeroSkillDto {
  slot: string;
  zhTwName: string;
  iconUrl: string;
}

export interface HeroTipElementDto {
  kind: string;
  badge: string;
  name: string;
  iconUrl: string;
}

export interface HeroTipDto {
  text: string;
  elements: HeroTipElementDto[];
}

export interface ArchmageLoopInfo {
  firstSlot: string;
  firstName: string;
  firstIconUrl: string;
  secondSlot: string;
  secondName: string;
  secondIconUrl: string;
  hasteNeeded: number;
  hasteWithPureMage: number;
  levelNote: string;
}

export interface LocalizedSummonerSpell {
  id: number;
  zhTwName: string;
  iconUrl: string;
}

export interface GuideAugmentRow {
  id: number;
  zhTwName: string;
  cnName: string;
  rarity: string;
  rank: number;
  tier: string;
  winRate: number;
  pickRate: number;
  sampleCount: number;
  iconUrl: string;
  weaponOfDestiny: WeaponOfDestinyTip | null;
}

export interface GuideBuildDto {
  key: string;
  name: string;
  winRate: number;
  pickRate: number;
  sampleCount: number;
  skillOrder: string;
  starterItems: LocalizedItem[];
  coreItems: LocalizedItem[];
  recommendedItems: LocalizedItem[];
  augments: GuideAugmentRow[];
}

export interface GuideAugmentBadge {
  id: number;
  zhTwName: string;
  cnName: string;
  rarity: string;
  iconUrl: string;
}

export interface LocalizedSpecialPlay {
  id: string;
  name: string;
  summary: string;
  skillOrder: string;
  skillLevelCaps: Record<string, number>;
  archmageLoop: ArchmageLoopInfo | null;
  requiredAugments: GuideAugmentBadge[];
  priorityAugments: GuideAugmentBadge[];
  recommendedItems: LocalizedItem[];
}

export interface GuideCombinationRow {
  rank: number;
  firstId: number;
  firstZhTwName: string;
  firstIconUrl: string;
  firstRarity: string;
  secondId: number;
  secondZhTwName: string;
  secondIconUrl: string;
  secondRarity: string;
  winRate: number;
  sampleCount: number;
}

export interface HeroGuidePayload {
  dataVersion: string;
  dataDate: string;
  hero: HeroIndexSummary;
  heroTitle: string;
  summonerSpells: LocalizedSummonerSpell[];
  skills: Record<string, HeroSkillDto>;
  skillOrder: string;
  heroTips: HeroTipDto[];
  defaultBuildKey: string;
  selectedBuildKey: string;
  builds: GuideBuildDto[];
  overallAugments: GuideAugmentRow[];
  specialPlaySubtitle: string;
  specialPlays: LocalizedSpecialPlay[];
  combinations: GuideCombinationRow[];
  /** No usable build or augment data upstream for this champion; the rest is still shown. */
  heroDataMissing?: boolean;
}

export interface ModelDownloadProgress {
  file: string;
  downloaded: number;
  total: number;
}

export interface HeroIndexSummary {
  id: number;
  slug: string;
  riotId: string;
  cnName: string;
  zhTwName: string;
  tier: string;
  rank: number;
  winRate: number;
  pickRate: number;
  iconUrl: string;
}

export interface LocalizedItem {
  id: number;
  zhTwName: string;
  cnName: string | null;
  iconUrl: string;
}

export interface LocalizedBuild {
  key: string;
  name: string;
  winRate: number;
  pickRate: number;
  sampleCount: number;
  skillOrder: string;
  coreItems: LocalizedItem[];
}

export interface BuildAugmentScore {
  buildKey: string;
  buildName: string;
  rank: number;
  winRate: number;
  flowDelta: number;
}

export interface SynergyMatch {
  partnerId: number;
  partnerZhTwName: string;
  partnerCnName: string;
  winRate: number;
  sampleCount: number;
}

export interface SpecialPlayTag {
  title: string;
  role: 'required' | 'priority' | string;
  summary: string;
  partnerAugments: string[];
}

export interface WeaponOfDestinyTip {
  itemId: number;
  itemZhTwName: string;
  itemIconUrl: string;
  winRate: number;
  sampleCount: number;
}

export interface MatchedAugment {
  id: number;
  zhTwName: string;
  cnName: string | null;
  matchMethod: string;
  score: number;
}

export interface CardBoxDto {
  left: number;
  top: number;
  width: number;
  height: number;
}

export interface CardRecommendation {
  slotIndex: number;
  rawOcrText: string;
  ocrConfidence: number;
  matched: MatchedAugment | null;
  rarity: string;
  tier: string;
  rank: number | null;
  winRate: number | null;
  pickRate: number | null;
  sampleCount: number | null;
  iconUrl: string;
  isBestPick: boolean;
  isRemovedFromPool: boolean;
  buildScores: BuildAugmentScore[];
  specialPlays: SpecialPlayTag[];
  synergies: SynergyMatch[];
  heroTips: string[];
  weaponOfDestiny: WeaponOfDestinyTip | null;
  boxNorm: CardBoxDto | null;
}

export interface TimingInfo {
  captureMs: number;
  ocrMs: number;
  matchMs: number;
  totalMs: number;
  modelName: string;
}

export interface AugmentRecommendationSnapshot {
  active: boolean;
  dataVersion: string;
  dataDate: string;
  hero: HeroIndexSummary | null;
  defaultBuildKey: string;
  builds: LocalizedBuild[];
  cards: CardRecommendation[];
  timing: TimingInfo;
  sourceNote: string;
  previewImageUrl: string | null;
  previewWidth: number | null;
  previewHeight: number | null;
}
