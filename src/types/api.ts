// API相关类型定义

export interface ApiConfig {
  VOICE: {
    BASE: string;
  };
  AUTH: string;
}

export interface ApiResponse<T = any> {
  success: boolean;
  data?: T;
  error?: string;
  message?: string;
}

export interface AuthResponse {
  token: string;
  user: {
    id: string;
    username: string;
    avatar?: string;
  };
}

export interface AvatarInfo {
  url: string;
  name: string;
  size?: number;
}

export interface BackgroundImageInfo {
  title: string;
  url: string;
  time: string;
  /** 所属子分类（子文件夹名；根目录为“根目录”） */
  category?: string;
  /** 来源："game" 或提供该背景图的插件 id。 */
  source?: string;
  plugin_id?: string | null;
}

export interface Clothes {
  title: string;
  avatar: string;
}

export interface Character {
  character_id: string;
  title: string;
  name: string;
  sub_name: string;
  info: string;
  avatar_path: string;
  clothes: Array<Clothes>;
  resource_folder?: string;
  /** 角色目录或设定文件已不存在 */
  resource_missing?: boolean;
  adventure_count?: number;
  total_adventures?: number;
  /** 来源："game" 或提供该角色的插件 id。 */
  source?: string;
  plugin_id?: string | null;
}

export interface CharacterSelectParams {
  user_id: string;
  character_id: string;
}

export interface SaveInfo {
  id: number;
  title: string;
  update_date: string;
  create_date: string;
  last_message?: string;
  screenshot?: string;
  /** 本存档绑定的身份名字（老存档 / 身份卡已删除时为 undefined） */
  identity_name?: string | null;
}

export interface MusicTrack {
  name: string;
  url: string;
  time: string;
  /** 所属子分类（子文件夹名；根目录为“根目录”） */
  category?: string;
  /** 来源："game" 或提供该音乐的插件 id。 */
  source?: string;
  plugin_id?: string | null;
  alias?: string;
  /** 相对音量 0-100 */
  volume?: number;
  description?: string;
}
