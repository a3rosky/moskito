using Moskito.Sync;
using Xunit;

namespace Moskito.Tests;

/// <summary>
/// Chiffrement des blobs de synchro : AES-GCM + PBKDF2 — roundtrip, secret
/// incorrect, paquets tronqués/altérés, jamais de clair dans le paquet.
/// </summary>
public class SyncCryptoTests
{
    private const string Secret = "D3mo-P@ss";

    [Fact]
    public void Roundtrip_RestitueLeContenu()
    {
        byte[] plain = "connexions de démonstration"u8.ToArray();
        byte[] packet = SyncCrypto.Encrypt(plain, Secret);
        byte[] result = SyncCrypto.Decrypt(packet, Secret);
        Assert.Equal(plain, result);
    }

    [Fact]
    public void Encrypt_ProduitUnPaquetDifferentAChaqueAppel()
    {
        byte[] plain = "meme contenu"u8.ToArray();
        byte[] first = SyncCrypto.Encrypt(plain, Secret);
        byte[] second = SyncCrypto.Encrypt(plain, Secret);
        Assert.NotEqual(first, second); // sel et nonce aléatoires
    }

    [Fact]
    public void Decrypt_MauvaisSecret_LeveSyncCryptoException()
    {
        byte[] packet = SyncCrypto.Encrypt("secret"u8.ToArray(), Secret);
        Assert.Throws<SyncCryptoException>(() => SyncCrypto.Decrypt(packet, "mauvais-secret"));
    }

    [Fact]
    public void Decrypt_PaquetTronque_LeveSyncCryptoException()
    {
        byte[] packet = SyncCrypto.Encrypt("contenu"u8.ToArray(), Secret);
        byte[] truncated = packet.AsSpan(0, packet.Length - 4).ToArray();
        Assert.Throws<SyncCryptoException>(() => SyncCrypto.Decrypt(truncated, Secret));
    }

    [Fact]
    public void Decrypt_PaquetAltere_LeveSyncCryptoException()
    {
        byte[] packet = SyncCrypto.Encrypt("contenu confidentiel"u8.ToArray(), Secret);
        packet[packet.Length - 1] ^= 0xFF; // altération du chiffré
        Assert.Throws<SyncCryptoException>(() => SyncCrypto.Decrypt(packet, Secret));
    }

    [Fact]
    public void Encrypt_LeClairNApparaitJamaisDansLePaquet()
    {
        byte[] plain = "mot-de-passe-demo-unique"u8.ToArray();
        byte[] packet = SyncCrypto.Encrypt(plain, Secret);

        // Aucune sous-séquence du clair ne doit apparaître dans le paquet chiffré.
        for (int i = 0; i < plain.Length - 3; i++)
        {
            byte[] fragment = plain.AsSpan(i, 4).ToArray();
            Assert.False(IndexOf(packet, fragment) >= 0, "Fragment en clair détecté dans le paquet.");
        }
    }

    [Fact]
    public void Encrypt_SecretVide_LeveArgumentException()
    {
        Assert.Throws<ArgumentException>(() => SyncCrypto.Encrypt("x"u8.ToArray(), string.Empty));
    }

    private static int IndexOf(byte[] haystack, byte[] needle)
    {
        for (int i = 0; i <= haystack.Length - needle.Length; i++)
        {
            bool found = true;
            for (int j = 0; j < needle.Length; j++)
            {
                if (haystack[i + j] != needle[j]) { found = false; break; }
            }
            if (found) return i;
        }
        return -1;
    }
}
