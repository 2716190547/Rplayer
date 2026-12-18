/**
 * 流媒体服务端 (Subsonic/Jellyfin/Emby) 桥接实现
 */

import type {
  StreamingApi,
  StreamingServerConfig,
  StreamingServerInput,
  StreamingPingResult,
  StreamingConnectResult,
  StreamingLibrarySnapshot,
  StreamingSearchResult,
} from "@shared/types/streaming";
import type { Album, Artist, Track } from "@shared/types/player";

const libraryUpdatedListeners = new Set<(serverId: string) => void>();

export const streamingBridge: StreamingApi = {
  loadServers: async () => ({
    servers: [],
    activeServerId: null,
  }),

  addServer: async (input: StreamingServerInput): Promise<StreamingServerConfig> => {
    return {
      id: "mock-" + Date.now(),
      name: input.name,
      type: input.type,
      url: input.url,
      username: input.username,
      hasPassword: Boolean(input.password),
    };
  },

  updateServer: async (serverId: string, input: StreamingServerInput): Promise<StreamingServerConfig> => {
    return {
      id: serverId,
      name: input.name,
      type: input.type,
      url: input.url,
      username: input.username,
      hasPassword: Boolean(input.password),
    };
  },

  removeServer: async (_serverId: string): Promise<void> => {},

  setActiveServer: async (_serverId: string | null): Promise<void> => {},

  testConnection: async (
    _input: StreamingServerInput,
    _serverId?: string,
  ): Promise<StreamingPingResult> => {
    return { ok: false, error: "流媒体服务暂未在当前平台配置" };
  },

  connect: async (_serverId: string): Promise<StreamingConnectResult> => {
    return { ok: false, error: "流媒体服务暂未在当前平台配置", code: "network" };
  },

  disconnect: async (_serverId: string): Promise<void> => {},

  getSnapshot: async (_serverId: string): Promise<StreamingLibrarySnapshot> => ({
    songs: [],
    albums: [],
    artists: [],
    playlists: [],
  }),

  sync: async (_serverId: string, _force?: boolean): Promise<boolean> => false,

  onLibraryUpdated: (callback: (serverId: string) => void) => {
    libraryUpdatedListeners.add(callback);
    return () => {
      libraryUpdatedListeners.delete(callback);
    };
  },

  search: async (_serverId: string, _query: string): Promise<StreamingSearchResult> => ({
    songs: [],
    albums: [],
    artists: [],
  }),

  getAlbumSongs: async (_serverId: string, _albumId: string): Promise<Track[]> => [],

  getPlaylistSongs: async (_serverId: string, _playlistId: string): Promise<Track[]> => [],

  getArtistAlbums: async (_serverId: string, _artistId: string): Promise<Album[]> => [],

  getArtistSongs: async (_serverId: string, _artistId: string): Promise<Track[]> => [],

  getStreamUrl: async (
    _serverId: string,
    _trackId: string,
    _playSessionId?: string,
  ): Promise<string> => "",

  getLyrics: async (
    _serverId: string,
    _trackId: string,
    _hint?: { artist?: string; title?: string },
  ): Promise<string | null> => null,
};
